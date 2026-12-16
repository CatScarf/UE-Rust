use super::*;

use std::sync::Weak;

struct FGeometryKey {
    revision: Weak<()>,
    transforms: Option<Box<[[[f64; 4]; 3]]>>,
    dynamic: Option<std::sync::Arc<[rhi::FRayTracingTriangle]>>,
    scene_base: rhi::FRayTracingSceneInstanceId,
    user_data: u32,
    instance_masks: std::sync::Arc<[rhi::FRayTracingInstanceMaskAndFlags]>,
    stride: usize,
}

impl FGeometryKey {
    /// Retain the identity and visibility of each immutable input stream.
    fn new(source: &rhi::FRHIRayTracingGeometry<'_>) -> Self {
        Self {
            dynamic: source.dynamic.clone(),
            revision: source.source.revision(),
            scene_base: source.scene_base,
            transforms: source.local.as_ref().map(|local| {
                local
                    .instances
                    .iter()
                    .map(|instance| instance.transform)
                    .collect()
            }),
            user_data: source.user_data,
            instance_masks: std::sync::Arc::clone(&source.instance_masks),
            stride: source.stride,
        }
    }

    /// Compare weak revisions without extending the lifetime of unloaded meshes.
    fn matches(&self, geometry: &rhi::FRHIRayTracingGeometry<'_>) -> bool {
        self.user_data == geometry.user_data
            && self.dynamic == geometry.dynamic
            && self.scene_base == geometry.scene_base
            && self.stride == geometry.stride
            && self.revision.ptr_eq(&geometry.source.revision())
            && self.instance_masks == geometry.instance_masks
            && match (&self.transforms, &geometry.local) {
                (Some(transforms), Some(source)) => transforms
                    .iter()
                    .copied()
                    .eq(source.instances.iter().map(|instance| instance.transform)),
                (None, None) => true,
                _ => false,
            }
    }
}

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
    instances: Resource,
    instance_bytes: u32,
    world_instances: Box<[FInstanceBuild]>,
    pre_view_translation: [f32; 3],
    top_scratch_bytes: u64,
    triangles: Resource,
    pending: Option<FBuild>,
}

struct FBuild {
    instance_count: u32,
    builds: Vec<FGeometryBuild>,
    instances: Resource,
    staging: Option<Resource>,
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
/// Share the default heap backing both inline attribute reads and AS input streams.
struct FGeometryBuffers {
    world: u64,
    positions: u64,
    indices: u64,
    indices16: u64,
}

impl FGeometryBuffers {
    /// Translate shader word offsets into addresses within the retained scene resource.
    fn new(resource: &Resource, table: &rhi::FRayTracingGeometryBuffer) -> Self {
        let base = address(resource);
        Self {
            world: base + 4 * u64::from(table.world),
            positions: base + 4 * u64::from(table.positions),
            indices: base + 4 * u64::from(table.indices),
            indices16: base + 4 * u64::from(table.indices16),
        }
    }

    /// Bind local indices relative to the position range of their source LOD.
    fn triangles(
        &self,
        segment: rhi::FRayTracingGeometrySegment,
    ) -> D3D12_RAYTRACING_GEOMETRY_DESC {
        let mut desc = D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
            VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
            ..Default::default()
        };
        desc.VertexBuffer.StrideInBytes = 12;
        match segment.stream {
            rhi::FRayTracingVertexRange::World { first_triangle } => {
                desc.VertexCount = segment.num_primitives * 3;
                desc.VertexBuffer.StartAddress = self.world + 36 * u64::from(first_triangle);
            }
            rhi::FRayTracingVertexRange::Indexed {
                first_vertex,
                num_vertices,
                first_index,
            } => {
                desc.VertexBuffer.StartAddress = self.positions + 12 * u64::from(first_vertex);
                desc.VertexCount = num_vertices;
                desc.IndexCount = segment.num_primitives * 3;
                match first_index {
                    rhi::FRayTracingIndexBuffer::Uint16(first) => {
                        desc.IndexBuffer = self.indices16 + 2 * u64::from(first);
                        desc.IndexFormat =
                            windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R16_UINT;
                    }
                    rhi::FRayTracingIndexBuffer::Uint32(first) => {
                        desc.IndexBuffer = self.indices + 4 * u64::from(first);
                        desc.IndexFormat = DXGI_FORMAT_R32_UINT;
                    }
                }
            }
        }
        D3D12_RAYTRACING_GEOMETRY_DESC {
            Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
            Flags: if segment.opaque {
                D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE
            } else {
                D3D12_RAYTRACING_GEOMETRY_FLAG_NONE
            },
            Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 { Triangles: desc },
        }
    }
}

/// Construct an array build for a BLAS or a complete instance stream.
fn inputs(kind: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE, addresses: Addresses) -> Inputs {
    Inputs {
        Type: kind,
        Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
        NumDescs: 1,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        Anonymous: addresses,
    }
}

type FPrebuildInfo = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO;

/// Query memory requirements while the borrowed geometry descriptor is still alive.
fn prebuild(device: &ID3D12Device5, build: Inputs) -> Result<FPrebuildInfo, String> {
    let mut info = FPrebuildInfo::default();
    #[allow(unsafe_code)]
    // SAFETY: All input pointers refer to live descriptors for the duration of the query.
    unsafe {
        device.GetRaytracingAccelerationStructurePrebuildInfo(&build, &mut info);
    }
    if info.ResultDataMaxSizeInBytes == 0 || info.ScratchDataSizeInBytes == 0 {
        return Err("Unsupported acceleration structure layout".into());
    }
    Ok(info)
}

/// Reserve a non-overlapping aligned span for an independent bottom-level build.
fn reserve_as(cursor: &mut u64, size: u64) -> Result<u64, String> {
    let start = *cursor;
    let align = u64::from(D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BYTE_ALIGNMENT);
    *cursor = start
        .checked_add(size)
        .and_then(|end| end.checked_next_multiple_of(align))
        .ok_or_else(|| format!("Acceleration structure range overflow at {start} + {size}"))?;
    Ok(start)
}

/// Allocate a GPU buffer without narrowing prebuild sizes.
fn storage(
    rhi: &FD3D12DynamicRHI,
    size: u64,
    state: D3D12_RESOURCE_STATES,
) -> Result<Resource, String> {
    let bytes = usize::try_from(size).map_err(|e| format!("DXR allocation size {size}: {e}"))?;
    rhi.default_buffer_in_state(bytes, state)
        .map_err(|e| format!("Allocate {bytes} bytes of DXR storage: {e}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FGeometryRange {
    stream: rhi::FRayTracingVertexRange,
    count: u32,
    opaque: bool,
}

struct FInstanceBuild {
    instance: rhi::FRayTracingInstance,
    result_offset: u64,
    first_segment: u32,
    mask: u8,
    flags: D3D12_RAYTRACING_INSTANCE_FLAGS,
}

struct FGeometryBuild {
    geometries: Box<[D3D12_RAYTRACING_GEOMETRY_DESC]>,
    result_offset: u64,
    scratch_offset: u64,
}

impl FInstanceBuild {
    /// Combine per-section visibility while retaining any-hit callbacks for mixed shadow policies.
    fn collect(
        instance: rhi::FRayTracingInstance,
        first_segment: u32,
        sections: &[rhi::FRayTracingGeometrySegment],
    ) -> Result<(Self, Vec<FGeometryRange>), String> {
        let first = sections.first().ok_or("Empty ray tracing instance")?;
        if first_segment > 0xffffff / 2 || sections.len() > 0xffffff {
            return Err(format!(
                "Invalid DXR segment range {first_segment}+{}",
                sections.len()
            ));
        }
        let mut flags = if first.reverse_culling {
            D3D12_RAYTRACING_INSTANCE_FLAG_NONE
        } else {
            D3D12_RAYTRACING_INSTANCE_FLAG_TRIANGLE_FRONT_COUNTERCLOCKWISE
        };
        let mut mask = 0;
        let mut geometries = Vec::with_capacity(sections.len());
        let shadow = rhi::FRayTracingInstanceMaskAndFlags::OPAQUE_SHADOW;
        let mut force_opaque = true;
        for &section in sections {
            if section.num_primitives == 0
                || section.num_primitives > u32::MAX / 3
                || section.reverse_culling != first.reverse_culling
            {
                return Err(format!(
                    "Invalid section at triangle {}",
                    section.first_primitive
                ));
            }
            if section.disable_triangle_culling {
                flags |= D3D12_RAYTRACING_INSTANCE_FLAG_TRIANGLE_CULL_DISABLE;
            }
            mask |= section.mask;
            force_opaque &= section.opaque && (section.mask ^ first.mask) & shadow == 0;
        }
        if force_opaque {
            flags |= D3D12_RAYTRACING_INSTANCE_FLAG_FORCE_OPAQUE;
        }
        for mut section in sections.iter().copied() {
            if mask & shadow != 0 && section.mask & shadow == 0 {
                section.opaque = false;
            }
            geometries.push(FGeometryRange {
                stream: section.stream,
                count: section.num_primitives,
                opaque: section.opaque,
            });
        }
        Ok((
            Self {
                first_segment,
                mask,
                flags,
                instance,
                result_offset: 0,
            },
            geometries,
        ))
    }
}

#[derive(Default)]
struct FGeometryBatch {
    instances: Vec<FInstanceBuild>,
    builds: Vec<FGeometryBuild>,
    result_bytes: u64,
    scratch_bytes: u64,
}

impl FGeometryBatch {
    /// Match build inputs and prebuild queries without retaining pointers to temporary descriptors.
    fn bottom_inputs(desc: &[D3D12_RAYTRACING_GEOMETRY_DESC]) -> Inputs {
        let mut build = inputs(
            D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
            Addresses {
                pGeometryDescs: desc.as_ptr(),
            },
        );
        build.NumDescs = desc.len() as u32;
        build
    }

    /// Bind every instance to the same TLAS build, preserving descriptor order.
    fn top_inputs(instances: &Resource, count: u32) -> Inputs {
        let mut top = inputs(
            D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
            Addresses {
                InstanceDescs: address(instances),
            },
        );
        top.NumDescs = count;
        top
    }

    /// Suballocate BLAS result and scratch ranges in the order consumed by the shader table.
    fn plan(
        device: &ID3D12Device5,
        vertices: &FGeometryBuffers,
        scene: &rhi::FRayTracingSceneBuildParams,
    ) -> Result<Self, String> {
        let mut batch = Self::default();
        batch.instances.reserve(scene.instances().len());
        let mut first_segment = 0u32;
        let mut offsets = std::collections::HashMap::new();
        for (index, (sections, input)) in scene.instances().enumerate() {
            let (mut instance, ranges) = FInstanceBuild::collect(input, first_segment, sections)
                .map_err(|e| format!("Collect TLAS instance {index}: {e}"))?;
            first_segment = first_segment
                .checked_add(ranges.len() as u32)
                .ok_or("DXR segment index overflow")?;
            instance.result_offset = match offsets.entry(ranges) {
                std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let offset = batch
                        .allocate(device, vertices, sections, entry.key())
                        .map_err(|e| format!("Allocate BLAS for instance {index}: {e}"))?;
                    *entry.insert(offset)
                }
            };
            batch.instances.push(instance);
        }
        Ok(batch)
    }

    /// Query and reserve a single BLAS for each distinct ordered list of geometry ranges.
    fn allocate(
        &mut self,
        device: &ID3D12Device5,
        buffers: &FGeometryBuffers,
        sections: &[rhi::FRayTracingGeometrySegment],
        ranges: &[FGeometryRange],
    ) -> Result<u64, String> {
        let geometries = sections
            .iter()
            .zip(ranges)
            .map(|(&section, range)| {
                buffers.triangles(rhi::FRayTracingGeometrySegment {
                    opaque: range.opaque,
                    ..section
                })
            })
            .collect::<Box<[_]>>();
        let info = prebuild(device, Self::bottom_inputs(&geometries))
            .map_err(|e| format!("Size shared BLAS: {e}"))?;
        let result_offset = reserve_as(&mut self.result_bytes, info.ResultDataMaxSizeInBytes)
            .map_err(|e| format!("Reserve BLAS result: {e}"))?;
        let scratch_offset = reserve_as(&mut self.scratch_bytes, info.ScratchDataSizeInBytes)
            .map_err(|e| format!("Reserve BLAS scratch: {e}"))?;
        self.builds.push(FGeometryBuild {
            geometries,
            result_offset,
            scratch_offset,
        });
        Ok(result_offset)
    }

    /// Keep the scene index independent of the two shader slots reserved per material.
    fn descriptors(
        instances: &[FInstanceBuild],
        bottom: &Resource,
        pre_view_translation: [f32; 3],
    ) -> Result<Vec<FRayTracingInstanceDescriptor>, String> {
        let base = address(bottom);
        instances
            .iter()
            .map(|build| {
                let instance_id = build.instance.id.raw();
                let acceleration_structure = base
                    .checked_add(build.result_offset)
                    .ok_or("Invalid BLAS address")?;
                Ok(FRayTracingInstanceDescriptor {
                    transform: build
                        .instance
                        .local_to_translated_world(pre_view_translation),
                    instance_id_and_mask: instance_id | (u32::from(build.mask) << 24),
                    contribution_and_flags: (build.first_segment * 2)
                        | ((build.flags.0 as u32) << 24),
                    acceleration_structure,
                })
            })
            .collect()
    }
}

/// Hardware instance descriptors use row-major affine transforms followed by two packed words.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FRayTracingInstanceDescriptor {
    transform: [[f32; 4]; 3],
    instance_id_and_mask: u32,
    contribution_and_flags: u32,
    acceleration_structure: u64,
}
const _: () = assert!(size_of::<FRayTracingInstanceDescriptor>() == 64);

impl FBuild {
    /// Record one build with disjoint result and scratch storage.
    fn submit(
        commands: &ID3D12GraphicsCommandList4,
        inputs: Inputs,
        destination: u64,
        scratch: u64,
    ) {
        let request = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
            Inputs: inputs,
            DestAccelerationStructureData: destination,
            ScratchAccelerationStructureData: scratch,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: Prebuild and recording share the same descriptors and fence-owned buffers.
        unsafe {
            commands.BuildRaytracingAccelerationStructure(&request, None);
        }
    }

    /// Publish all preceding builds before reading their results or reusing scratch.
    fn barrier(list: &ID3D12GraphicsCommandList) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
            },
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The null UAV resource orders every preceding acceleration structure write.
        unsafe {
            list.ResourceBarrier(&[barrier]);
        }
    }

    /// Schedule independent BLAS builds together and reuse scratch only after their barrier.
    fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        commands: &ID3D12GraphicsCommandList4,
        bottom: &Resource,
        top: &Resource,
    ) {
        let base = address(bottom);
        let scratch = address(&self.scratch);
        for build in &self.builds {
            Self::submit(
                commands,
                FGeometryBatch::bottom_inputs(&build.geometries),
                base + build.result_offset,
                scratch + build.scratch_offset,
            );
        }
        Self::barrier(list);
        let top_inputs = FGeometryBatch::top_inputs(&self.instances, self.instance_count);
        Self::submit(commands, top_inputs, address(top), scratch);
        Self::barrier(list);
    }
}

impl FScene {
    /// Build indexed object-space meshes and world-space procedural geometry together.
    fn new(
        rhi: &FD3D12DynamicRHI,
        device: &ID3D12Device5,
        sources: &[rhi::FRHIRayTracingGeometry<'_>],
        pre_view_translation: [f32; 3],
    ) -> Result<Option<Self>, String> {
        let data = rhi::FRayTracingSceneBuildParams::collect(sources)
            .map_err(|e| format!("Collect DXR leaves: {e}"))?;
        if data.segments.is_empty() {
            return Ok(None);
        }
        let table = data
            .shader_table()
            .map_err(|e| format!("Pack inline DXR metadata: {e}"))?;
        let count = table.rows().len() as u32;
        let bytes = bytemuck::cast_slice(table.rows());
        let staging = upload(rhi, bytes).map_err(|e| format!("Stage DXR geometry: {e}"))?;
        let triangles = rhi
            .buffer(bytes.len(), D3D12_HEAP_TYPE_DEFAULT)
            .map_err(|e| format!("Allocate DXR geometry: {e}"))?;
        let vertices = FGeometryBuffers::new(&triangles, &table);
        let batch = FGeometryBatch::plan(device, &vertices, &data)
            .map_err(|e| format!("Plan DXR build: {e}"))?;
        let state = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
        let bottom = storage(rhi, batch.result_bytes, state)
            .map_err(|e| format!("Allocate BLAS pool: {e}"))?;
        let descriptors =
            FGeometryBatch::descriptors(&batch.instances, &bottom, pre_view_translation)
                .map_err(|e| format!("Encode TLAS: {e}"))?;
        let instances = upload(rhi, bytemuck::cast_slice(&descriptors))
            .map_err(|e| format!("Upload instances: {e}"))?;
        let top_info = prebuild(
            device,
            FGeometryBatch::top_inputs(&instances, descriptors.len() as u32),
        )
        .map_err(|e| format!("Size TLAS: {e}"))?;
        let top = storage(rhi, top_info.ResultDataMaxSizeInBytes, state)
            .map_err(|e| format!("Allocate TLAS: {e}"))?;
        let scratch = storage(
            rhi,
            batch.scratch_bytes.max(top_info.ScratchDataSizeInBytes),
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Allocate DXR scratch: {e}"))?;

        let instance_bytes = u32::try_from(std::mem::size_of_val(descriptors.as_slice()))
            .map_err(|e| format!("Measure DXR instance stream: {e}"))?;
        let pending = Some(FBuild {
            instance_count: descriptors.len() as u32,
            instances: instances.clone(),
            staging: Some(staging),
            scratch,
            builds: batch.builds,
        });
        let keys = sources.iter().map(FGeometryKey::new).collect();
        tracing::info!(
            world_triangles = data.vertices.len(),
            indexed_triangles = (data.indices.len() + data.indices16.len()) / 3,
            index_bytes = data.indices.len() * 4 + data.indices16.len() * 2,
            indexed_vertices = data.positions.len(),
            bottom_level_builds = pending.as_ref().map_or(0, |build| build.builds.len()),
            primitives = sources.len(),
            instances = descriptors.len(),
            blas_bytes = batch.result_bytes,
            scratch_bytes = batch.scratch_bytes,
            "Prepared D3D12 inline ray tracing scene"
        );
        Ok(Some(Self {
            count,
            keys,
            bottom,
            top,
            triangles,
            instances,
            instance_bytes,
            world_instances: batch.instances.into_boxed_slice(),
            top_scratch_bytes: top_info.ScratchDataSizeInBytes,
            pre_view_translation,
            pending,
        }))
    }

    /// Rebuild the top level from absolute transforms without touching retained vertex and BLAS pools.
    fn translate_view(
        &mut self,
        rhi: &FD3D12DynamicRHI,
        pre_view_translation: [f32; 3],
    ) -> Result<bool, String> {
        if self.pre_view_translation == pre_view_translation {
            return Ok(self.pending.is_some());
        }
        let descriptors =
            FGeometryBatch::descriptors(&self.world_instances, &self.bottom, pre_view_translation)
                .map_err(|e| format!("Translate DXR instance descriptors: {e}"))?;
        let instances = upload(rhi, bytemuck::cast_slice(&descriptors))
            .map_err(|e| format!("Upload translated instance buffer: {e}"))?;
        if let Some(build) = &mut self.pending {
            build.instances = instances.clone();
        } else {
            let scratch = storage(
                rhi,
                self.top_scratch_bytes,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )
            .map_err(|e| format!("Allocate translated TLAS scratch: {e}"))?;
            self.pending = Some(FBuild {
                instance_count: descriptors.len() as u32,
                instances: instances.clone(),
                staging: None,
                scratch,
                builds: Vec::new(),
            });
        }
        self.instances = instances;
        self.pre_view_translation = pre_view_translation;
        Ok(true)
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

        if let Some(staging) = &build.staging {
            FD3D12DynamicRHI::transition(
                list,
                &self.triangles,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            #[allow(unsafe_code)]
            // SAFETY: Staging holds exactly one entry per triangle. Both resources survive the frame fence.
            unsafe {
                list.CopyBufferRegion(&self.triangles, 0, staging, 0, self.count as u64 * 8);
            }
            FD3D12DynamicRHI::transition(
                list,
                &self.triangles,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
        }
        build.record(list, &commands, &self.bottom, &self.top);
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

    /// Rebuild only the top level when the primary origin changes without geometry edits.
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
            s.keys.len() == sources.len()
                && s.keys.iter().zip(sources).all(|(k, g)| k.matches(g))
                && s.keys.windows(2).zip(sources.windows(2)).all(|(a, b)| {
                    std::sync::Arc::ptr_eq(&a[0].instance_masks, &a[1].instance_masks)
                        == std::sync::Arc::ptr_eq(&b[0].instance_masks, &b[1].instance_masks)
                })
        });
        let translation = frame.layout.ray_tracing_pre_view_translation;
        let changed = if !reuse {
            self.scene = None;
            self.scene = FScene::new(rhi, &self.device, sources, translation)
                .map_err(|e| format!("Create static ray tracing scene: {e}"))?;
            if self.scene.is_none() {
                return Ok(was);
            }
            true
        } else {
            self.scene
                .as_mut()
                .ok_or("Missing retained DXR scene")?
                .translate_view(rhi, translation)
                .map_err(|e| format!("Update translated world space: {e}"))?
        };
        let (slot, stride) = textures.ray_views();
        self.scene
            .as_ref()
            .ok_or("Missing inline scene")?
            .bind(&rhi.device, slot, stride);
        Ok(changed)
    }

    /// Capture the retained instance stream and segment lookup even after the build fence.
    pub(super) fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        if let Some(scene) = &self.scene {
            scene
                .record(list)
                .map_err(|e| format!("Record acceleration structures: {e}"))?;
            if dump.active() {
                dump.upload_range(
                    "FRayTracingScene.InstanceBuffer",
                    &scene.instances,
                    "FRayTracingInstanceDescriptor",
                    0,
                    scene.instance_bytes,
                )
                .map_err(|e| format!("Capture TLAS instance records: {e}"))?;
                dump.shader_records(&scene.triangles, scene.count)
                    .map_err(|e| format!("Capture inline ray tracing binding data: {e}"))?;
            }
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

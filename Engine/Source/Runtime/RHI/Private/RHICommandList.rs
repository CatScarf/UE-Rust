use render_core::FShaderParameters;
use std::{ops::Range, sync::Arc};

pub enum FRHIScenePart<'a> {
    Parameters(Range<usize>),
    Geometry(&'a FShaderParameters),
    Mips {
        allocation: &'a Arc<Vec<[f32; 4]>>,
        rows: Range<usize>,
    },
}

/// Borrow a static mesh LOD in object space for the lifetime of the scene submission.
#[derive(Clone, Copy)]
pub struct FRayTracingGeometryInstance<'a> {
    pub positions: &'a [[f32; 3]],
    pub indices: &'a [u32],
    pub first_face: usize,
    pub transform: [[f64; 4]; 3],
}

/// Map acceleration structure primitives to the original packed material leaves.
pub struct FRayTracingGeometrySource<'a> {
    /// A component-local page carries one transform and no mesh card owner index.
    pub standalone: bool,
    pub instances: Arc<[FRayTracingGeometryInstance<'a>]>,
    pub face_order: &'a [usize],
}

pub type FRayTracingTriangle = [[f32; 3]; 3];

pub struct FRHIRayTracingGeometry<'a> {
    pub dynamic: Option<Arc<[FRayTracingTriangle]>>,
    pub scene_base: crate::FRayTracingSceneInstanceId,
    pub local: Option<FRayTracingGeometrySource<'a>>,
    pub source: &'a FShaderParameters,
    pub user_data: u32,
    pub instance_masks: Arc<[crate::FRayTracingInstanceMaskAndFlags]>,
    pub stride: usize,
}

#[derive(Clone)]
pub struct FRHIExternalImage {
    pub name: &'static str,
    pub extent: [u32; 2],
    pub texels: Arc<Vec<[f32; 3]>>,
}

#[derive(Default)]
pub struct FRHISceneLayout<'a> {
    pub primitive_labels: Vec<(&'a str, &'a str)>,
    pub external_images: Vec<FRHIExternalImage>,
    pub ray_geometry: Vec<FRHIRayTracingGeometry<'a>>,
    /// Translation shared by the primary TLAS and its inline ray queries.
    pub ray_tracing_pre_view_translation: [f32; 3],
    parts: Vec<FRHIScenePart<'a>>,
    header_bytes: usize,
    bytes: usize,
}

impl<'a> FRHISceneLayout<'a> {
    /// Keep the copy order identical to the shader's view-relative row addressing.
    pub fn parts(&self) -> &[FRHIScenePart<'a>] {
        &self.parts
    }

    /// Recover a contiguous dynamic table from the same disjoint spans used by the GPU upload.
    pub fn parameter_table<'b>(
        &self,
        scene: &'b [u8],
        [row, words]: [usize; 2],
    ) -> Result<&'b [u8], String> {
        let start = row.checked_mul(16).ok_or("Scene row address overflow")?;
        let size = words.checked_mul(4).ok_or("Scene table length overflow")?;
        let end = start.checked_add(size).ok_or("Scene table end overflow")?;
        if end > self.bytes || size == 0 {
            return Err(format!("Invalid scene table range {start}..{end}"));
        }
        let mut base = 0usize;
        for part in &self.parts {
            let bytes = match part {
                FRHIScenePart::Parameters(range) => {
                    if start >= base && end - base <= range.len() {
                        let first = range.start + (start - base);
                        return scene
                            .get(first..first + size)
                            .ok_or_else(|| format!("Missing scene table at {first}"));
                    }
                    range.len()
                }
                FRHIScenePart::Geometry(data) => data.bytes().len(),
                FRHIScenePart::Mips { rows, .. } => rows.len() * 16,
            };
            base += bytes;
            if base > start {
                break;
            }
        }
        Err(format!(
            "Scene range {start}..{end} does not identify a parameter table"
        ))
    }

    /// Report the byte address of the next view's first parameter.
    pub fn byte_count(&self) -> usize {
        self.bytes
    }

    /// Bound the joined shader resource by its byte-addressable range.
    fn advance(&mut self, length: usize) -> Result<(), String> {
        if length == 0 || !length.is_multiple_of(16) {
            return Err(format!("Invalid scene span {length}"));
        }
        let end = self
            .bytes
            .checked_add(length)
            .ok_or("Scene length overflow")?;
        if end > u32::MAX as usize {
            return Err(format!("Scene byte address overflow at {end}"));
        }
        self.bytes = end;
        Ok(())
    }

    /// Reference the just-written view header within the frame's small dynamic byte stream.
    pub fn parameters(&mut self, source: &FShaderParameters) -> Result<(), String> {
        let end = source.bytes().len();
        let len = end
            .checked_sub(self.header_bytes)
            .ok_or("Parameters rewound during a view family")?;
        self.advance(len)
            .map_err(|e| format!("Parameter rows: {e}"))?;
        self.parts
            .push(FRHIScenePart::Parameters(self.header_bytes..end));
        self.header_bytes = end;
        Ok(())
    }

    /// Preserve immutable BVH and triangle arrays at their original addresses.
    pub fn geometry(&mut self, source: &'a FShaderParameters) -> Result<(), String> {
        self.advance(source.bytes().len())
            .map_err(|e| format!("Geometry rows: {e}"))?;
        self.parts.push(FRHIScenePart::Geometry(source));
        Ok(())
    }

    /// Bind a validated packed mip tail without touching texels on the render thread.
    pub fn texture(
        &mut self,
        allocation: &'a Arc<Vec<[f32; 4]>>,
        rows: Range<usize>,
    ) -> Result<(), String> {
        let bytes = allocation
            .get(rows.clone())
            .map(std::mem::size_of_val)
            .ok_or_else(|| format!("Texture rows {rows:?} exceed {}", allocation.len()))?;
        self.advance(bytes)
            .map_err(|e| format!("Texture span: {e}"))?;
        self.parts.push(FRHIScenePart::Mips { allocation, rows });
        Ok(())
    }
}

use render_core::render_graph_allocator::{FRDGAllocator, RenderThreadToken};
use render_core::render_graph_builder::FRDGBuilder;
use render_core::render_graph_definitions::{
    ERDGPassFlags as Flags, ERHIAccess as Access, FRDGResourceHandle,
};
use render_core::render_graph_pass::{FRDGExecutionStats, FRDGPassContext};
use render_core::render_graph_resources as graph_resources;

/// Persistent atlas bindings in the order shared by the material and lighting descriptors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum ERHIRadiosityTexture {
    Depth,
    Albedo,
    Normal,
    Emissive,
    Direct,
    Final,
    Indirect,
    Frames,
    Trace,
    Filtered,
    Red,
    Green,
    Blue,
    HitDistance,
}

impl ERHIRadiosityTexture {
    pub const CHANNELS: [Self; 3] = [Self::Red, Self::Green, Self::Blue];
    pub const INTEGRATED: [Self; 3] = [Self::Indirect, Self::Frames, Self::Final];

    /// Keep capture names independent of transient descriptor table offsets.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Depth => "Lumen.SurfaceCache.Depth",
            Self::Albedo => "Lumen.SurfaceCache.Albedo",
            Self::Normal => "Lumen.SurfaceCache.Normal",
            Self::Emissive => "Lumen.SurfaceCache.Emissive",
            Self::Direct => "Lumen.SceneDirectLighting",
            Self::Final => "Lumen.SceneFinalLighting",
            Self::Indirect => "Lumen.SceneIndirectLighting",
            Self::Frames => "Lumen.Radiosity.NumFramesAccumulatedAtlas",
            Self::Trace => "Lumen.Radiosity.TraceRadianceAtlas",
            Self::Filtered => "Lumen.Radiosity.FilteredTraceRadianceAtlas",
            Self::Red => "Lumen.Radiosity.ProbeSHRedAtlas",
            Self::Green => "Lumen.Radiosity.ProbeSHGreenAtlas",
            Self::Blue => "Lumen.Radiosity.ProbeSHBlueAtlas",
            Self::HitDistance => "Lumen.Radiosity.TraceHitDistanceAtlas",
        }
    }

    /// Project the material atlas into the sampling domain of each persistent output.
    fn descriptor(
        self,
        layout: super::FRHIRadiosityLayout,
        compressed: bool,
    ) -> graph_resources::FRDGTextureDesc {
        let extent = match self {
            Self::Frames => layout.history,
            Self::Red | Self::Green | Self::Blue => layout.probes,
            Self::Trace | Self::Filtered | Self::HitDistance => layout.rays,
            _ => layout.physical,
        };
        let format = match self {
            Self::Depth => "PF_G16",
            Self::Albedo if compressed => "PF_BC7",
            Self::Normal if compressed => "PF_BC5",
            Self::Emissive if compressed => "PF_BC6H",
            Self::Albedo => "PF_R8G8B8A8",
            Self::Normal => "PF_R8G8",
            Self::Frames => "PF_G8",
            Self::Red | Self::Green | Self::Blue => "PF_FloatRGBA",
            Self::HitDistance => "PF_R16F",
            _ => "PF_FloatR11G11B10",
        };
        graph_resources::FRDGTextureDesc::texture_2d(extent, format)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ERHIRadiosityPass {
    Clear,
    Build,
    Arguments,
    Trace,
    Filter,
    Convert,
    Integrate,
    Publish,
}

impl ERHIRadiosityPass {
    /// Use the dispatch record produced for the matching thread group size.
    pub fn argument_slot(self) -> Option<u64> {
        match self {
            Self::Trace => Some(3),
            Self::Filter => Some(0),
            Self::Convert => Some(2),
            Self::Integrate => Some(4),
            _ => None,
        }
    }

    /// Select the compiled kernel from the shared pipeline array.
    pub fn pipeline(self) -> Option<usize> {
        match self {
            Self::Clear => Some(4),
            Self::Build => Some(5),
            Self::Arguments => Some(6),
            Self::Trace => Some(0),
            Self::Filter => Some(1),
            Self::Convert => Some(2),
            Self::Integrate => Some(3),
            Self::Publish => None,
        }
    }

    /// Describe the exact targets produced by this shader permutation.
    pub fn outputs(self, occlusion: bool) -> &'static [ERHIRadiosityTexture] {
        use ERHIRadiosityTexture as T;
        match self {
            Self::Trace if occlusion => &[T::Trace, T::HitDistance],
            Self::Trace => &[T::Trace],
            Self::Filter => &[T::Filtered],
            Self::Convert => &T::CHANNELS,
            Self::Integrate => &T::INTEGRATED,
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ERHIRadiosityBinding {
    Texture(ERHIRadiosityTexture),
    TileQueue,
    Arguments,
}

impl ERHIRadiosityBinding {
    /// Preserve the dispatch queue names used by offline capture consumers.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Texture(layer) => layer.name(),
            Self::TileQueue => "Lumen.RadiosityTiles",
            Self::Arguments => "Lumen.RadiosityIndirectArgs",
        }
    }
}

#[derive(Clone, Copy)]
struct FRadiosityViews<'g> {
    layers: [graph_resources::FRDGTextureRef<'g>; 13],
    distance: Option<graph_resources::FRDGTextureRef<'g>>,
    queue: graph_resources::FRDGBufferRef<'g>,
    arguments: graph_resources::FRDGBufferRef<'g>,
}

#[derive(Clone, Copy)]
pub struct FRHIRadiosityCommand {
    pub stage: ERHIRadiosityPass,
    textures: [FRDGResourceHandle; 13],
    distance: Option<FRDGResourceHandle>,
    queue: FRDGResourceHandle,
    arguments: FRDGResourceHandle,
}

impl FRHIRadiosityCommand {
    /// Recover a physical binding without converting a graph ID into a descriptor offset.
    pub fn binding(self, resource: FRDGResourceHandle) -> Result<ERHIRadiosityBinding, String> {
        use ERHIRadiosityBinding as B;
        use ERHIRadiosityTexture as T;
        if self.queue == resource {
            return Ok(B::TileQueue);
        }
        if self.arguments == resource {
            return Ok(B::Arguments);
        }
        if self.distance == Some(resource) {
            return Ok(B::Texture(T::HitDistance));
        }
        for layer in [
            T::Depth,
            T::Albedo,
            T::Normal,
            T::Emissive,
            T::Direct,
            T::Final,
            T::Indirect,
            T::Frames,
            T::Trace,
            T::Filtered,
            T::Red,
            T::Green,
            T::Blue,
        ] {
            if self.textures[layer as usize] == resource {
                return Ok(B::Texture(layer));
            }
        }
        Err(format!(
            "Unknown resource {resource:?} for {:?}",
            self.stage
        ))
    }
}

impl<'g> FRadiosityViews<'g> {
    /// Retain only typed physical identities when the setup borrow ends.
    fn command(self, stage: ERHIRadiosityPass) -> FRHIRadiosityCommand {
        FRHIRadiosityCommand {
            stage,
            textures: self.layers.map(|layer| layer.handle()),
            distance: self.distance.map(|layer| layer.handle()),
            queue: self.queue.handle(),
            arguments: self.arguments.handle(),
        }
    }

    /// Import the previous bounce and its page-local history before assigning writers.
    fn register(
        graph: &mut FRDGBuilder<'g, FRHIRadiosityCommand>,
        layout: super::FRHIRadiosityLayout,
        occlusion: bool,
        compressed: bool,
    ) -> Result<Self, String> {
        use ERHIRadiosityTexture as T;
        let mut import = |layer: T| {
            graph
                .register_external_texture(
                    layer.name(),
                    layer.descriptor(layout, compressed),
                    Access::SRV_COMPUTE,
                )
                .map_err(|e| format!("Import {}: {e}", layer.name()))
        };
        let layers = [
            import(T::Depth)?,
            import(T::Albedo)?,
            import(T::Normal)?,
            import(T::Emissive)?,
            import(T::Direct)?,
            import(T::Final)?,
            import(T::Indirect)?,
            import(T::Frames)?,
            import(T::Trace)?,
            import(T::Filtered)?,
            import(T::Red)?,
            import(T::Green)?,
            import(T::Blue)?,
        ];
        let distance = occlusion
            .then(|| import(T::HitDistance))
            .transpose()
            .map_err(|e| format!("Import probe visibility: {e}"))?;
        let mut buffer = |binding: ERHIRadiosityBinding, elements| {
            graph
                .register_external_buffer(
                    binding.name(),
                    graph_resources::FRDGBufferDesc {
                        bytes_per_element: 4,
                        elements,
                    },
                    Access::UAV_COMPUTE,
                )
                .map_err(|e| format!("Import {}: {e}", binding.name()))
        };
        let words = layout
            .tile_capacity
            .checked_add(1)
            .ok_or("Radiosity counter exceeds the tile buffer")?;
        let queue = buffer(ERHIRadiosityBinding::TileQueue, words)?;
        let arguments = buffer(ERHIRadiosityBinding::Arguments, 15)?;
        Ok(Self {
            layers,
            distance,
            queue,
            arguments,
        })
    }

    /// Order the counter reset, depth validation and indirect argument writes.
    fn compact(self, graph: &mut FRDGBuilder<'g, FRHIRadiosityCommand>) -> Result<(), String> {
        use ERHIRadiosityPass as P;
        use ERHIRadiosityTexture as T;
        graph
            .add_pass("ClearRadiosityTiles", Flags::COMPUTE, |p| {
                p.buffer_uav(self.queue, false)?;
                Ok(self.command(P::Clear))
            })
            .map_err(|e| format!("Clear probe counter: {e}"))?;
        graph
            .add_pass("BuildRadiosityTiles", Flags::COMPUTE, |p| {
                p.srv(self.layers[T::Depth as usize])?;
                p.buffer_uav(self.queue, true)?;
                Ok(self.command(P::Build))
            })
            .map_err(|e| format!("Compact valid probes: {e}"))?;
        graph
            .add_pass("IndirectArgs", Flags::COMPUTE, |p| {
                p.buffer_uav(self.queue, true)?;
                p.buffer_uav(self.arguments, false)?;
                Ok(self.command(P::Arguments))
            })
            .map_err(|e| format!("Build indirect dispatches: {e}"))?;
        Ok(())
    }

    /// Bind page geometry and the compacted queue for a ray or probe dispatch.
    fn probe_inputs(
        self,
        p: &mut render_core::render_graph_parameter::FRDGPassSetup<'_, 'g>,
    ) -> Result<(), String> {
        use ERHIRadiosityTexture as T;
        p.indirect_args(self.arguments)
            .map_err(|e| format!("Read probe dispatch: {e}"))?;
        p.buffer_uav(self.queue, true)
            .map_err(|e| format!("Read compacted probes: {e}"))?;
        p.srv(self.layers[T::Depth as usize])
            .map_err(|e| format!("Read surface depth: {e}"))?;
        p.srv(self.layers[T::Normal as usize])
            .map_err(|e| format!("Read surface normal: {e}"))?;
        Ok(())
    }

    /// Load untouched atlas regions and replace only the probes selected by this update.
    fn trace(
        self,
        graph: &mut FRDGBuilder<'g, FRHIRadiosityCommand>,
        filter: bool,
    ) -> Result<(), String> {
        use ERHIRadiosityPass as P;
        use ERHIRadiosityTexture as T;
        graph
            .add_pass("Trace", Flags::COMPUTE, |p| {
                self.probe_inputs(p)?;
                p.srv(self.layers[T::Final as usize])?;
                p.uav_mip(self.layers[T::Trace as usize], 0, 0, true)?;
                if let Some(hit) = self.distance {
                    p.uav_mip(hit, 0, 0, true)?;
                }
                Ok(self.command(P::Trace))
            })
            .map_err(|e| format!("Trace incident radiance: {e}"))?;
        if filter {
            graph
                .add_pass("SpatialFilterProbeRadiance", Flags::COMPUTE, |p| {
                    self.probe_inputs(p)?;
                    p.srv(self.layers[T::Trace as usize])?;
                    if let Some(hit) = self.distance {
                        p.srv(hit)?;
                    }
                    p.uav_mip(self.layers[T::Filtered as usize], 0, 0, true)?;
                    Ok(self.command(P::Filter))
                })
                .map_err(|e| format!("Filter incident radiance: {e}"))?;
        }
        graph
            .add_pass("ConvertToSH", Flags::COMPUTE, |p| {
                self.probe_inputs(p)?;
                let source = if filter { T::Filtered } else { T::Trace };
                p.srv(self.layers[source as usize])?;
                for layer in T::CHANNELS {
                    p.uav_mip(self.layers[layer as usize], 0, 0, true)?;
                }
                Ok(self.command(P::Convert))
            })
            .map_err(|e| format!("Project RGB probe coefficients: {e}"))?;
        Ok(())
    }

    /// Resolve spherical harmonics against the material and retain untouched lighting tiles.
    fn integrate(self, graph: &mut FRDGBuilder<'g, FRHIRadiosityCommand>) -> Result<(), String> {
        use ERHIRadiosityPass as P;
        use ERHIRadiosityTexture as T;
        graph
            .add_pass("Integrate", Flags::COMPUTE, |p| {
                p.indirect_args(self.arguments)?;
                for layer in [
                    T::Depth,
                    T::Normal,
                    T::Albedo,
                    T::Emissive,
                    T::Direct,
                    T::Red,
                    T::Green,
                    T::Blue,
                ] {
                    p.srv(self.layers[layer as usize])?;
                }
                if let Some(hit) = self.distance {
                    p.srv(hit)?;
                }
                for layer in T::INTEGRATED {
                    p.uav_mip(self.layers[layer as usize], 0, 0, true)?;
                }
                Ok(self.command(P::Integrate))
            })
            .map_err(|e| format!("Accumulate surface radiance: {e}"))?;
        graph
            .add_pass("Publish", Flags::COMPUTE | Flags::NEVER_CULL, |p| {
                for layer in T::INTEGRATED {
                    p.srv(self.layers[layer as usize])?;
                }
                p.buffer_uav(self.arguments, true)?;
                Ok(self.command(P::Publish))
            })
            .map_err(|e| format!("Publish surface cache lighting: {e}"))?;
        Ok(())
    }
}

impl super::FRHIRadiosityParameters {
    /// Compile the live interreflection chain against a single immutable set of atlas dimensions.
    pub fn execute_graph(
        self,
        allocator: &mut FRDGAllocator,
        layout: super::FRHIRadiosityLayout,
        compressed: bool,
        emit: impl for<'pass> FnMut(FRDGPassContext<'pass>, FRHIRadiosityCommand) -> Result<(), String>,
    ) -> Result<FRDGExecutionStats, String> {
        let expected = self
            .layout(layout.physical)
            .map_err(|e| format!("Validate radiosity layout: {e}"))?;
        if layout != expected || !self.enabled {
            return Err(format!(
                "Inactive or mismatched radiosity layout {layout:?}"
            ));
        }
        RenderThreadToken::scope(|owner| {
            FRDGBuilder::execute(
                allocator,
                owner,
                |graph| {
                    let views = FRadiosityViews::register(
                        graph,
                        layout,
                        self.needs_hit_distance(),
                        compressed,
                    )
                    .map_err(|e| format!("Create probe graph views: {e}"))?;
                    views
                        .compact(graph)
                        .map_err(|e| format!("Schedule probe work: {e}"))?;
                    views
                        .trace(graph, self.filter_kernel != 0)
                        .map_err(|e| format!("Schedule ray transport: {e}"))?;
                    views
                        .integrate(graph)
                        .map_err(|e| format!("Schedule bounce integration: {e}"))
                },
                emit,
            )
            .map_err(|e| format!("Execute radiosity graph: {e}"))
        })
    }
}

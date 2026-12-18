use render_core::vertex::FVertexFactory;

#[path = "../Public/RHIDefinitions.rs"]
mod definitions;
pub use definitions::ERasterizerCullMode;

#[path = "RHICommandList.rs"]
mod command_list;
#[path = "RHIResources.rs"]
mod resources;
pub use command_list::FRayTracingTriangle;
pub use command_list::{
    ERHIRadiosityBinding, ERHIRadiosityPass, ERHIRadiosityTexture, FRHIRadiosityCommand,
};
pub use command_list::{FRHIExternalImage, FRHIRayTracingGeometry, FRHISceneLayout, FRHIScenePart};
pub use command_list::{FRayTracingGeometryInstance, FRayTracingGeometrySource};
pub use resources::FRayTracingIndexBuffer;
pub use resources::{FRHICopyTextureInfo, FRHITextureDesc, FUpdateTextureRegion2D};
pub use resources::{
    FRayTracingGeometryBuffer, FRayTracingInstance, FRayTracingSceneInstanceId,
    FRayTracingVertexRange,
};
pub use resources::{
    FRayTracingGeometrySegment, FRayTracingInstanceMaskAndFlags, FRayTracingSceneBuildParams,
};

/// Screen selection geometry in camera-relative coordinates.
pub struct FRHIHitProxyPass<'a> {
    pub extent: [u32; 2],
    pub transform: [[f32; 4]; 4],
    pub vertices: &'a [FSimpleElementVertex],
    pub indices: &'a [u32],
}

#[derive(Clone, Copy, PartialEq)]
pub struct FSimpleElementVertex {
    pub color: [u8; 4],
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub id: [u8; 4],
}

impl FSimpleElementVertex {
    /// Pack constant per-quad SubUV data into the particle permutation's second color stream.
    pub fn sub_uv(atlas: [u16; 2], image: f32) -> Result<[u8; 4], String> {
        let [columns, rows] = atlas.map(u32::from);
        if !(1..=4096).contains(&columns)
            || !(1..=4096).contains(&rows)
            || !image.is_finite()
            || image < 0.
            || image >= (columns * rows) as f32
        {
            return Err(format!("Invalid sprite frame {image} in {columns}x{rows}"));
        }
        let next = image as u32 + 1;
        if next >= columns * rows || image.fract() == 0. {
            return Ok([0; 4]);
        }
        // A row transition implies at least two rows, leaving zero for horizontal steps.
        let horizontal = columns - 1;
        let vertical = if next.is_multiple_of(columns) {
            rows - 1
        } else {
            0
        };
        let high = (horizontal >> 8) | ((vertical >> 8) << 4);
        Ok([
            horizontal as u8,
            vertical as u8,
            high as u8,
            (image.fract() * 255.).round() as u8,
        ])
    }
}

impl FRHIHitProxyPass<'_> {
    /// Reject malformed index buffers and non-finite clip transforms before recording.
    pub fn validate(&self) -> Result<(), String> {
        FRHITextureDesc {
            extent: self.extent,
            num_mips: 1,
        }
        .validate()
        .map_err(|e| format!("Hit target: {e}"))?;
        if self.vertices.is_empty()
            || self.indices.is_empty()
            || !self.indices.len().is_multiple_of(3)
            || self
                .indices
                .iter()
                .any(|&i| i as usize >= self.vertices.len())
        {
            return Err("Invalid hit proxy triangle list".into());
        }
        if self.transform.as_flattened().iter().any(|v| !v.is_finite())
            || self
                .vertices
                .iter()
                .any(|v| v.position.iter().chain(&v.uv).any(|x| !x.is_finite()))
        {
            return Err("Non-finite hit proxy geometry".into());
        }
        Ok(())
    }
}

/// A pane-local indexed mesh batch for hardware wireframe rendering.
pub struct FRHIWireframe {
    pub view_index: usize,
    pub rect: [u32; 4],
    pub transform: [[f32; 4]; 4],
    pub vertices: Vec<FSimpleElementVertex>,
    pub indices: Vec<u32>,
}

/// Default-layout opaque material interpolants before render-target conversion.
#[derive(Clone, Copy, PartialEq)]
pub struct FGBufferVertex {
    pub primitive: u32,
    pub coordinates: [[f32; 2]; 2],
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub properties: [f32; 4],
    pub base_color: [f32; 3],
    pub vertex_color: [u8; 4],
    pub extra_uv: [f32; 4],
}

#[derive(Clone, Copy)]
pub enum EGBufferChannel {
    Deferred,
    WorldNormal,
    Metallic,
    Specular,
    Roughness,
    MaterialAO,
    BaseColor,
}

impl EGBufferChannel {
    /// Select the native normal, surface property or base color attachment for a visualization.
    pub fn attachment(self) -> usize {
        match self {
            Self::Deferred => 3,
            Self::WorldNormal => 0,
            Self::Metallic | Self::Specular | Self::Roughness => 1,
            Self::BaseColor | Self::MaterialAO => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ERHITextureComponent {
    Red,
    Green,
    Blue,
    Alpha,
    One,
}

pub struct FRHIGBufferTexture {
    pub image: FRHIMeshTexture,
    pub srgb: bool,
    pub components: [ERHITextureComponent; 4],
}

#[derive(Clone, Default)]
pub struct FRHIMaterialShader {
    pub extra_uv: [u8; 7],
    pub object_bounds: bool,
    pub scene_depth: bool,
    pub sky_light: bool,
    pub scene_color: bool,
    pub custom_depth: bool,
    pub custom_stencil: bool,
    pub world_to_clip: bool,
    pub view_size: bool,
    pub world_to_local: bool,
    pub local_to_world: bool,
    pub vertex_color: bool,
    pub separate_color: bool,
    pub separate_extra_uv: bool,
    pub uniforms: Vec<[f32; 4]>,
    pub tangent_space: bool,
    pub attachment: usize,
    pub decal: bool,
    pub decal_outputs: [bool; 4],
    pub decal_modulate: bool,
    pub decal_alpha_composite: bool,
    pub vertex_code: Option<std::sync::Arc<Vec<u8>>>,
    pub code: std::sync::Arc<Vec<u8>>,
    pub resources: Vec<std::sync::Arc<FRHIGBufferTexture>>,
}

/// A contiguous source-instance interval inside a shared GBuffer command.
#[derive(Clone, Debug, PartialEq)]
pub struct FRHICardRange {
    pub negative_determinant: bool,
    pub cull_mode: ERasterizerCullMode,
    pub instance: usize,
    pub first: u32,
    pub count: u32,
}

/// An indexed section clipped to one surface cache owner.
#[derive(Clone, Debug, PartialEq)]
pub struct FRHICardDraw {
    pub negative_determinant: bool,
    pub cull_mode: ERasterizerCullMode,
    pub section: usize,
    pub first: u32,
    pub count: u32,
}

impl FRHICardDraw {
    /// Preserve determinant sign even when both windings are rasterized.
    pub fn facing(&self) -> ECardMaterialFacing {
        ECardMaterialFacing::for_mesh(
            self.cull_mode == ERasterizerCullMode::None,
            self.negative_determinant,
        )
    }
}

/// Select the page constants used to orient material normals on a back-facing fragment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum ECardMaterialFacing {
    Single,
    Double,
    Mirrored,
}

impl ECardMaterialFacing {
    /// Encode the two-sided sign independently from winding-based culling.
    pub fn for_mesh(two_sided: bool, negative_determinant: bool) -> Self {
        if !two_sided {
            Self::Single
        } else if negative_determinant {
            Self::Mirrored
        } else {
            Self::Double
        }
    }

    /// Encode the primitive determinant only for the two-sided material permutation.
    pub fn determinant(self) -> f32 {
        match self {
            Self::Single => 0.,
            Self::Double => 1.,
            Self::Mirrored => -1.,
        }
    }
}

/// A visible triangle interval with uniform material winding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FRHIMeshDrawSpan {
    pub indices: std::ops::Range<u32>,
    pub cull_mode: ERasterizerCullMode,
    pub facing: ECardMaterialFacing,
}

impl FRHIMeshDrawSpan {
    /// Join adjacent triangles only when the same rasterizer state applies to both.
    pub fn append(
        spans: &mut Vec<Self>,
        indices: std::ops::Range<u32>,
        cull_mode: ERasterizerCullMode,
        facing: ECardMaterialFacing,
    ) {
        if indices.is_empty() {
            return;
        }
        if let Some(tail) = spans.last_mut()
            && tail.cull_mode == cull_mode
            && tail.facing == facing
            && tail.indices.end == indices.start
        {
            tail.indices.end = indices.end;
        } else {
            spans.push(Self {
                indices,
                cull_mode,
                facing,
            });
        }
    }

    /// Walk sorted visibility and material intervals without reordering transparent surfaces.
    pub fn intersect(
        mut sections: &[Self],
        visible: impl IntoIterator<Item = std::ops::Range<u32>>,
        mut emit: impl FnMut(&Self, std::ops::Range<u32>),
    ) {
        for region in visible {
            while let Some((span, rest)) = sections.split_first() {
                if span.indices.start >= region.end {
                    break;
                }
                let begin = span.indices.start.max(region.start);
                let end = span.indices.end.min(region.end);
                if begin < end {
                    emit(span, begin..end);
                }
                if span.indices.end > region.end {
                    break;
                }
                sections = rest;
            }
            if sections.is_empty() {
                return;
            }
        }
    }
}

pub struct FRHIGBufferSection {
    pub card_ranges: Vec<FRHICardRange>,
    pub primitive: u32,
    pub receives_decals: bool,
    pub card_shader: Option<std::sync::Arc<FRHIMaterialShader>>,
    pub nanite: bool,
    pub shadow_depth: Option<std::sync::Arc<FRHIMaterialShader>>,
    pub selection_depth: Option<std::sync::Arc<FRHIMaterialShader>>,
    pub custom_depth: Option<(u8, std::sync::Arc<FRHIMaterialShader>)>,
    pub translucent_distance: Option<f32>,
    pub spans: Vec<FRHIMeshDrawSpan>,
    pub vertex_bounds: Option<([f32; 3], f32)>,
    pub pixel_shader: Option<std::sync::Arc<FRHIMaterialShader>>,
    pub first: u32,
    pub count: u32,
    pub textures: [Option<std::sync::Arc<FRHIGBufferTexture>>; 2],
}

pub struct FRHIDynamicGeometry {
    pub first_section: usize,
    pub geometry: std::sync::Arc<FRHIIndexedGeometry>,
}

#[derive(Default, PartialEq)]
pub struct FRHIIndexedGeometry {
    pub vertices: Vec<FGBufferVertex>,
    pub indices: Vec<u32>,
    pub extended_uvs: Vec<[[f32; 4]; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FRHIShadowDraw {
    pub cull_mode: ERasterizerCullMode,
    pub section: usize,
    pub spans: Vec<std::ops::Range<u32>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIShadowCascade {
    pub split_near: f32,
    pub split_far: f32,
    pub fade_start: f32,
    pub depth_span: f32,
    pub count: u32,
    pub bias: f32,
    pub slope: f32,
    pub sharpen: f32,
    pub amount: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FRHIProjectedShadow {
    pub one_pass_point: bool,
    pub cascade: Option<FRHIShadowCascade>,
    pub light: usize,
    pub origin: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub scale: f32,
    pub near: f32,
    pub transform: [[f32; 4]; 4],
    pub rect: [u32; 3],
    pub draws: Vec<FRHIShadowDraw>,
}

impl FRHIProjectedShadow {
    /// Retain original draw order and combine adjacent ranges sharing the same raster state.
    pub fn append_shadow_span(
        &mut self,
        section: usize,
        mode: ERasterizerCullMode,
        span: std::ops::Range<u32>,
    ) {
        if span.is_empty() {
            return;
        }
        let cull_mode = if self.one_pass_point {
            mode.inverse()
        } else {
            mode
        };
        if let Some(last) = self.draws.last_mut()
            && last.section == section
            && last.cull_mode == cull_mode
        {
            if let Some(tail) = last.spans.last_mut()
                && tail.end == span.start
            {
                tail.end = span.end;
            } else {
                last.spans.push(span);
            }
        } else {
            self.draws.push(FRHIShadowDraw {
                section,
                cull_mode,
                spans: std::iter::once(span).collect(),
            });
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FRHIShadowAtlas {
    pub animated: bool,
    pub extent: [u32; 2],
    pub projections: Vec<FRHIProjectedShadow>,
}

/// Orthographic draw ranges and material constants for a single Lumen page.
#[derive(Clone, Debug, PartialEq)]
pub struct FRHICardPage {
    pub resample_last_lighting: bool,
    pub copy_card_index: Option<u32>,
    pub axis_x_flipped: bool,
    pub retain_in_place: bool,
    pub card_uv_rect: [f32; 4],
    pub card_index: usize,
    pub page_index: u32,
    pub rect: [[u32; 2]; 2],
    pub destination: [[u32; 2]; 2],
    pub transform: [[f32; 4]; 4],
    pub view: [[f32; 4]; 12],
    pub sections: Vec<FRHICardDraw>,
}

impl FRHICardPage {
    /// Encode the two uint4 rows for a rasterized page's previous lighting lookup.
    pub fn resample_data(&self) -> [[u32; 4]; 2] {
        self.history_rows(false)
    }

    /// Invalidate all history when the physical cache was recreated.
    pub fn history_rows(&self, clear: bool) -> [[u32; 4]; 2] {
        let source = if self.resample_last_lighting && !clear {
            self.card_index as u32
        } else {
            u32::MAX
        };
        let copy = self.copy_card_index.filter(|_| !clear).map_or(0, |index| {
            index.wrapping_add(1) | (u32::from(self.axis_x_flipped) << 31)
        });
        [[source, copy, 0, 0], self.card_uv_rect.map(f32::to_bits)]
    }

    /// Enumerate the 8 by 8 card tiles using the capture rectangle index as the high field.
    pub fn resample_tiles(&self, rect_index: u32) -> impl Iterator<Item = u32> {
        let [lo, hi] = self.rect;
        let [width, height] = std::array::from_fn(|axis| hi[axis].saturating_sub(lo[axis]) / 8);
        (0..height).flat_map(move |y| (0..width).map(move |x| (rect_index << 8) | (y << 4) | x))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct FRHIRadiosityParameters {
    pub enabled: bool,
    pub filter_kernel: u32,
    pub probe_occlusion_strength: f32,
    pub capture_hit_distance: bool,
    pub temporal: bool,
    pub max_frames: u32,
    pub jitter_index: i32,
    pub trace_bias: [f32; 2],
    pub max_ray_intensity: f32,
    pub plane_depth_scale: f32,
    pub probe_spacing: u32,
    pub hemisphere_resolution: u32,
    pub max_trace_distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRHIRadiosityLayout {
    pub physical: [u32; 2],
    pub history: [u32; 2],
    pub probes: [u32; 2],
    pub rays: [u32; 2],
    pub tile_capacity: u32,
    pub tiles_per_card_tile: u32,
    pub probes_per_card_tile: u32,
    pub rays_per_probe: u32,
}
/// Track which probe resources were exported by the previous lighting pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct FRHIRadiosityHistory {
    exported: Option<FRHIRadiosityParameters>,
}

impl FRHIRadiosityHistory {
    /// Suppress page invalidation when no indirect lighting pass consumes the indices.
    pub fn indirect_lighting_valid(&self, current: FRHIRadiosityParameters) -> bool {
        !current.enabled
            || self.exported.is_some_and(|old| {
                old.probe_spacing == current.probe_spacing
                    && old.hemisphere_resolution == current.hemisphere_resolution
                    && (current.probe_occlusion_strength == 0. || old.probe_occlusion_strength > 0.)
            })
    }

    /// Export the probe set only when the final lighting input and dispatch budget exist.
    pub fn finish_frame(
        &mut self,
        current: FRHIRadiosityParameters,
        final_lighting_valid: bool,
        has_budget: bool,
    ) {
        if !current.enabled || !final_lighting_valid {
            self.exported = None;
        } else if has_budget {
            self.exported = Some(current);
        } else if !self.indirect_lighting_valid(current) {
            self.exported = None;
        }
    }
}

impl FRHIRadiosityParameters {
    /// Check the persistent probe grid and optional hit plane independently of shader weights.
    pub fn compatible_atlas(self, next: Self) -> bool {
        self.enabled == next.enabled
            && self.probe_spacing == next.probe_spacing
            && self.hemisphere_resolution == next.hemisphere_resolution
            && self.needs_hit_distance() == next.needs_hit_distance()
    }

    /// Keep the inspection plane independent of depth weighting in the gather.
    pub fn needs_hit_distance(self) -> bool {
        self.enabled && (self.capture_hit_distance || self.probe_occlusion_strength > 0.)
    }

    /// Reserve the sign bit for the trace write while preserving the interpolation coefficient.
    pub fn probe_occlusion_word(self) -> u32 {
        self.probe_occlusion_strength.abs().to_bits() | (u32::from(self.needs_hit_distance()) << 31)
    }

    /// Keep the sampling period separate from the temporal integration permutation.
    pub fn temporal_period(self, typed_uav: bool) -> u32 {
        if typed_uav && self.temporal {
            self.max_frames.max(1)
        } else {
            1
        }
    }

    /// Bind the spatial kernel, history switch and signed jitter index as independent words.
    pub fn filter_constants(self, typed_uav: bool) -> [u32; 2] {
        [
            self.filter_kernel
                | (u32::from(typed_uav && self.temporal) << 2)
                | (self.temporal_period(typed_uav) << 3),
            self.jitter_index as u32,
        ]
    }

    /// Preserve the surface cache minimum distance between the two ray transport passes.
    pub fn ray_constants(self, minimum_distance: f32) -> [u32; 5] {
        [
            self.trace_bias[0],
            self.trace_bias[1],
            minimum_distance,
            self.max_ray_intensity,
            self.plane_depth_scale,
        ]
        .map(f32::to_bits)
    }

    /// Derive all atlas extents and dispatch limits from the same sampling lattice.
    pub fn layout(self, physical: [u32; 2]) -> Result<FRHIRadiosityLayout, String> {
        let spacing = self.probe_spacing;
        let side = self.hemisphere_resolution;
        if !matches!(spacing, 1 | 2 | 4 | 8)
            || !(1..=16).contains(&side)
            || !self.max_trace_distance.is_finite()
            || self.filter_kernel > 2
            || self.max_frames > u32::MAX >> 3
            || !(0.0..=1.0).contains(&self.probe_occlusion_strength)
            || !self.trace_bias.iter().all(|v| v.is_finite())
            || !self.plane_depth_scale.is_finite()
            || !self.max_ray_intensity.is_finite()
            || self.max_trace_distance <= 0.0
            || physical
                .iter()
                .any(|&n| n == 0 || n > 65535 || !n.is_multiple_of(8))
        {
            return Err(format!("Invalid Lumen lattice {self:?} at {physical:?}"));
        }
        let history = physical.map(|n| n / 8);
        let probes = physical.map(|n| n / spacing);
        let rays = probes.map(|n| n * side);
        let probes_per_card_tile = (8 / spacing).pow(2);
        let tiles_per_card_tile = if spacing >= 4 {
            probes_per_card_tile
        } else {
            1
        };
        let tile_capacity = history[0]
            .checked_mul(history[1])
            .and_then(|n| n.checked_mul(tiles_per_card_tile))
            .filter(|&n| n < u32::MAX)
            .ok_or_else(|| format!("Radiosity queue overflow at {physical:?}"))?;
        Ok(FRHIRadiosityLayout {
            physical,
            history,
            probes,
            rays,
            tile_capacity,
            tiles_per_card_tile,
            probes_per_card_tile,
            rays_per_probe: side * side,
        })
    }

    /// Pack the view constants consumed by all card transport kernels.
    pub fn sampling_word(self, tiles: u32) -> Result<u32, String> {
        if tiles > (u32::MAX >> 7)
            || !(1..=16).contains(&self.hemisphere_resolution)
            || !matches!(self.probe_spacing, 1 | 2 | 4 | 8)
        {
            return Err(format!(
                "Unrepresentable sampling grid {self:?} with {tiles} tiles"
            ));
        }
        Ok(self.probe_spacing.trailing_zeros() | (self.hemisphere_resolution << 2) | (tiles << 7))
    }
}

impl FRHIRadiosityLayout {
    /// Bound the largest live queue before the GPU rejects uncovered texels.
    pub fn dispatch_capacity(self, tiles: u32) -> Result<u32, String> {
        let work = tiles
            .checked_mul(self.tiles_per_card_tile)
            .ok_or_else(|| format!("Radiosity tile count overflow for {tiles} tiles"))?;
        if work > self.tile_capacity {
            return Err(format!(
                "Radiosity queue needs {work} entries, reserved {}",
                self.tile_capacity
            ));
        }
        tiles
            .checked_mul(self.probes_per_card_tile)
            .and_then(|n| n.checked_mul(self.rays_per_probe))
            .ok_or_else(|| format!("Radiosity ray count overflow for {tiles} tiles"))?;
        Ok(work)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESurfaceCacheCompression {
    Disabled,
    #[default]
    UAVAliasing,
    CopyTextureRegion,
}

impl ESurfaceCacheCompression {
    /// Decode the surface cache compression selector before applying adapter restrictions.
    pub fn from_setting(value: u32) -> Self {
        match value {
            1 => Self::UAVAliasing,
            2 => Self::CopyTextureRegion,
            _ => Self::Disabled,
        }
    }

    /// Select only supported encoders without implicitly enabling the slower region copy path.
    pub fn supported(self, bc: bool, aliasing: bool) -> Self {
        match self {
            Self::UAVAliasing if bc && aliasing => self,
            Self::CopyTextureRegion if bc => self,
            _ => Self::Disabled,
        }
    }
}

#[derive(Debug)]
pub struct FRHISurfaceCacheSamples {
    pub capacity: u32,
    pub samples: Vec<[u32; 2]>,
    pub high_res_last_used: Vec<u32>,
}

#[derive(Clone, Default, Debug)]
pub struct FRHISurfaceCacheFeedback {
    latest: std::sync::Arc<std::sync::Mutex<Option<FRHISurfaceCacheSamples>>>,
}

impl PartialEq for FRHISurfaceCacheFeedback {
    /// Keep frame equality independent of asynchronous changes to the completed payload.
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.latest, &other.latest)
    }
}

impl FRHISurfaceCacheFeedback {
    /// Size one element per native scene tile after padding the rendering extent.
    pub fn capacity([width, height]: [u32; 2]) -> Result<u32, String> {
        FRHISurfaceCacheFeedbackParameters::default()
            .capacity([width, height])
            .map_err(|e| format!("Size default feedback: {e}"))
    }

    /// Decode a fenced allocation and clamp the append counter to the actual UAV size.
    pub fn publish(&self, capacity: u32, data: &[u8]) -> Result<(), String> {
        self.publish_with_usage(capacity, data, &[])
            .map_err(|e| format!("Publish compacted requests: {e}"))
    }

    /// Decode compacted requests and the matching high-resolution page usage plane atomically.
    pub fn publish_with_usage(
        &self,
        capacity: u32,
        data: &[u8],
        page_usage: &[u8],
    ) -> Result<(), String> {
        let (timestamps, remainder) = page_usage.as_chunks::<8>();
        if !remainder.is_empty() {
            return Err(format!(
                "Partial high resolution page record in {} bytes",
                page_usage.len()
            ));
        }
        let high_res_last_used = timestamps
            .iter()
            .map(|stamp| u32::from_le_bytes(stamp.as_chunks::<4>().0[0]))
            .collect();
        let (words, tail) = data.as_chunks::<8>();
        let Some((header, payload)) = words.split_first() else {
            return Err("Missing surface feedback allocator".into());
        };
        if capacity == 0 || !tail.is_empty() {
            return Err(format!(
                "Invalid surface feedback allocation of {} bytes",
                data.len()
            ));
        }
        let limit = u32::try_from(payload.len())
            .map_err(|e| format!("Compacted feedback capacity: {e}"))?;
        let count = u32::from_le_bytes(header.as_chunks::<4>().0[0]).min(limit);
        let samples = payload[..count as usize]
            .iter()
            .map(|pair| {
                let words = pair.as_chunks::<4>().0;
                [u32::from_le_bytes(words[0]), u32::from_le_bytes(words[1])]
            })
            .collect();
        let mut latest = self
            .latest
            .lock()
            .map_err(|e| format!("Publish surface feedback: {e}"))?;
        *latest = Some(FRHISurfaceCacheSamples {
            capacity,
            samples,
            high_res_last_used,
        });
        Ok(())
    }

    /// Detach the latest finished submission from the render scene that owns it.
    pub fn take(&self) -> Result<Option<FRHISurfaceCacheSamples>, String> {
        self.latest
            .lock()
            .map(|mut data| data.take())
            .map_err(|e| format!("Lock surface feedback: {e}"))
    }
}

/// Describe one surface feedback dispatch without retaining a renderer object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHISurfaceCacheFeedbackParameters {
    pub enabled: bool,
    pub tile_size: u32,
    pub unique_elements: u32,
    pub res_level_bias: f32,
}

impl Default for FRHISurfaceCacheFeedbackParameters {
    /// Initialize the standard feedback grid for an opaque view.
    fn default() -> Self {
        Self {
            enabled: true,
            tile_size: 16,
            unique_elements: 1024,
            res_level_bias: -0.5,
        }
    }
}

impl FRHISurfaceCacheFeedbackParameters {
    /// Validate power-of-two addressing before reserving UAV ranges.
    pub fn capacity(self, [width, height]: [u32; 2]) -> Result<u32, String> {
        if !self.tile_size.is_power_of_two()
            || self.tile_size > 256
            || !self.unique_elements.is_power_of_two()
            || self.unique_elements > 16384
            || !self.res_level_bias.is_finite()
        {
            return Err(format!("Invalid surface feedback grid {self:?}"));
        }
        let tiles = |extent: u32| {
            extent
                .checked_next_multiple_of(8)
                .map(|padded| padded.div_ceil(self.tile_size))
        };
        tiles(width)
            .zip(tiles(height))
            .and_then(|(x, y)| x.checked_mul(y))
            .filter(|&n| n > 0)
            .ok_or_else(|| format!("Invalid feedback extent {width}x{height}"))
    }

    /// Pack both in-tile sample coordinates and the wrap mask into one shader word.
    pub fn tile_word(self, [x, y]: [u32; 2]) -> Result<u32, String> {
        if x >= self.tile_size
            || y >= self.tile_size
            || self.tile_size > 256
            || !self.tile_size.is_power_of_two()
        {
            return Err(format!(
                "Feedback sample {x},{y} outside tile {}",
                self.tile_size
            ));
        }
        Ok(x | (y << 8) | ((self.tile_size - 1) << 16))
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct FRHICardCapture {
    pub feedback_parameters: FRHISurfaceCacheFeedbackParameters,
    pub feedback: FRHISurfaceCacheFeedback,
    pub feedback_jitter: [u32; 2],
    pub feedback_frame: u32,
    pub compression: ESurfaceCacheCompression,
    /// Frozen before virtual allocation changes so old addresses still identify the source lighting.
    pub previous_cards: std::sync::Arc<[u8]>,
    pub previous_page_table: std::sync::Arc<[u8]>,
    pub radiosity: FRHIRadiosityParameters,
    pub reset: bool,
    /// Scene buffer slices in float4 rows and element counts for the two raw tables.
    pub card_data: [usize; 2],
    pub mesh_data: [usize; 2],
    pub page_table: [usize; 2],
    pub instance_map: [usize; 2],
    pub primitive_map: [usize; 2],
    pub lighting: [[usize; 2]; 10],
    pub direct_lights: [usize; 2],
    pub direct_light_slots: Vec<u32>,
    pub diffuse_color_boost: f32,
    pub size: [u32; 2],
    pub atlas_size: [u32; 2],
    pub pages: Vec<FRHICardPage>,
}

impl FRHICardCapture {
    /// Pack each rectangular page followed by its tiles in native row-major order.
    pub fn resample_work_lists(&self, clear: bool) -> Result<(Vec<u8>, Vec<u8>), String> {
        if self.pages.len() > 1 << 24 {
            return Err(format!(
                "Card capture exceeds packed rectangle capacity: {}",
                self.pages.len()
            ));
        }
        let mut pages = Vec::with_capacity(self.pages.len() * 32);
        let mut tiles = Vec::new();
        for (index, page) in self.pages.iter().enumerate() {
            let [lo, hi] = page.rect;
            for axis in 0..2 {
                let width = hi[axis]
                    .checked_sub(lo[axis])
                    .ok_or_else(|| format!("Inverted capture page {index}"))?;
                if width == 0
                    || width > 128
                    || !width.is_multiple_of(8)
                    || !lo[axis].is_multiple_of(8)
                {
                    return Err(format!(
                        "Invalid tile span for capture {index}: {:?}",
                        page.rect
                    ));
                }
            }
            if !clear && let Some(source) = page.copy_card_index {
                if source >= 0x7fff_ffff {
                    return Err(format!(
                        "Card copy index {source} overlaps the reflection bit"
                    ));
                }
                self.validate_lookup(source as usize, false)
                    .map_err(|e| format!("Validate material source for rectangle {index}: {e}"))?;
            }
            let rows = page.history_rows(clear);
            if !clear && page.resample_last_lighting {
                self.validate_lookup(page.card_index, true)
                    .map_err(|e| format!("Validate history of rectangle {index}: {e}"))?;
            }
            for word in rows.into_iter().flatten() {
                pages.extend_from_slice(&word.to_le_bytes());
            }
            for tile in page.resample_tiles(index as u32) {
                tiles.extend_from_slice(&tile.to_le_bytes());
            }
        }
        if tiles.is_empty() || tiles.len() / 4 > 65535 {
            return Err(format!(
                "Invalid history dispatch size {} tiles",
                tiles.len() / 4
            ));
        }
        Ok((pages, tiles))
    }

    /// Validate the locked material mip or the high-resolution lighting mip before raw loads.
    fn validate_lookup(&self, index: usize, high_resolution: bool) -> Result<(), String> {
        let row = index
            .checked_mul(7 * 16)
            .and_then(|v| v.checked_add(4 * 16))
            .ok_or_else(|| format!("Overflow in previous card offset {index}"))?;
        let word = |offset: usize| -> Result<u32, String> {
            let bytes = self
                .previous_cards
                .get(offset..offset + 4)
                .ok_or_else(|| format!("Missing previous mip descriptor for card {index}"))?;
            Ok(u32::from_le_bytes(
                bytes
                    .try_into()
                    .map_err(|e| format!("Read card word: {e}"))?,
            ))
        };
        let mip = row + usize::from(high_resolution) * 8;
        let size = word(mip).map_err(|e| format!("Read previous mip size: {e}"))?;
        let first = word(mip + 4).map_err(|e| format!("Read previous mip address: {e}"))?;
        let pages = u64::from(size & 65535) * u64::from(size >> 16);
        if pages == 0 || (u64::from(first) + pages) * 8 > self.previous_page_table.len() as u64 {
            return Err(format!(
                "Card {index} addresses old mip {first}+{pages} outside {} entries",
                self.previous_page_table.len() / 8
            ));
        }
        Ok(())
    }
}

pub struct FRHIDecalDraw {
    pub matrix: [[f32; 4]; 4],
    pub world_to_decal: [[f32; 4]; 3],
    pub color: [f32; 4],
    pub lifetime_opacity: f32,
    pub screen_size_fade: f32,
    pub determinant_negative: bool,
    pub shader: std::sync::Arc<FRHIMaterialShader>,
}

pub struct FRHIBasePass {
    pub decals: Vec<FRHIDecalDraw>,
    pub receives_decals_mask: Vec<u32>,
    pub geometry_origin: [f32; 3],
    pub card_capture: FRHICardCapture,
    pub editor_triangles: Vec<FSimpleElementVertex>,
    pub dynamic_geometry: Option<FRHIDynamicGeometry>,
    pub shadows: FRHIShadowAtlas,
    pub clock: [f32; 2],
    pub sv_position_to_translated_world: [[f32; 4]; 4],
    pub origin: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub sections: Vec<FRHIGBufferSection>,
    pub rect: [u32; 4],
    pub transform: [[f32; 4]; 4],
    pub geometry: std::sync::Arc<FRHIIndexedGeometry>,
    pub channel: EGBufferChannel,
}

pub struct FRHIView {
    pub base_pass: Option<FRHIBasePass>,
    pub scissor: [i32; 4],
    pub scene_offset: usize,
}

#[repr(C, align(16))]
#[derive(
    Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters,
)]
pub struct FRHIColorCorrectionParameters {
    pub operators: [[f32; 4]; 20],
    pub thresholds: [f32; 4],
    pub white_balance: [f32; 4],
    pub grading_lut: [f32; 4],
}

#[repr(C, align(16))]
#[derive(
    Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters,
)]
pub struct FRHIColorGradingParameters {
    pub curve: [f32; 4],
    pub white_clip: f32,
    pub blue_correction: f32,
    pub expand_gamut: f32,
    pub tone_curve_amount: f32,
    pub shaper: [f32; 3],
    pub lut_max: f32,
}

impl FRHIColorGradingParameters {
    pub const LUT_SIZE: u32 = 32;

    /// Describe the single-mip packed Filmic volume shared by the compute and display passes.
    pub fn descriptor() -> render_core::render_graph_resources::FRDGTextureDesc {
        render_core::render_graph_resources::FRDGTextureDesc {
            extent: [Self::LUT_SIZE; 3],
            array_size: 1,
            mip_count: 1,
            format: "PF_A2B10G10R10",
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EFXAAQuality {
    Q0,
    Q1,
    Q2,
    Q3,
    Q4,
    Q5,
}

impl EFXAAQuality {
    pub const ALL: [Self; 6] = [Self::Q0, Self::Q1, Self::Q2, Self::Q3, Self::Q4, Self::Q5];

    /// Clamp a console quality level to a compiled desktop permutation.
    pub const fn from_level(level: u32) -> Self {
        match level {
            0 => Self::Q0,
            1 => Self::Q1,
            2 => Self::Q2,
            3 => Self::Q3,
            4 => Self::Q4,
            _ => Self::Q5,
        }
    }
}

#[repr(C, align(16))]
#[derive(
    Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters,
)]
pub struct FFXAAParameters {
    pub inverse_extent: [f32; 2],
    pub viewport_min: [f32; 2],
    pub viewport_max: [f32; 2],
    pub subpixel: f32,
    pub edge_threshold: f32,
    pub edge_threshold_min: f32,
    pub edge_sharpness: f32,
    pub console_threshold: f32,
    pub console_threshold_min: f32,
}

impl FFXAAParameters {
    /// Convert the valid input rect into the padded texture's bilinear sampling bounds.
    pub fn new([width, height]: [u32; 2], [x, y]: [u32; 2]) -> Result<Self, String> {
        if width == 0 || height == 0 || width > x || height > y {
            return Err(format!("Invalid FXAA rect {width}x{height} in {x}x{y}"));
        }
        let dx = 1. / x as f32;
        let dy = 1. / y as f32;
        Ok(Self {
            inverse_extent: [dx, dy],
            viewport_min: [0.5 * dx, 0.5 * dy],
            viewport_max: [(width as f32 - 0.5) * dx, (height as f32 - 0.5) * dy],
            subpixel: 0.75,
            edge_threshold: 0.166,
            edge_threshold_min: 0.0833,
            edge_sharpness: 8.,
            console_threshold: 0.125,
            console_threshold_min: 0.05,
        })
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EUpscaleMethod {
    Nearest = 1,
    Bilinear,
    Directional,
    CatmullRom,
    Lanczos,
    Gaussian,
}

#[repr(C, align(16))]
#[derive(
    Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters,
)]
pub struct FUpscaleParameters {
    pub input_extent: [f32; 2],
    pub input_inverse: [f32; 2],
    pub input_size: [f32; 2],
    pub output_inverse: [f32; 2],
    pub softness: f32,
    pub method: u32,
    pub output_size: [f32; 2],
}

impl FUpscaleParameters {
    /// Map destination pixel centers into the valid portion of a padded primary attachment.
    pub fn new(
        input: [u32; 2],
        size: [u32; 2],
        output: [u32; 2],
        method: EUpscaleMethod,
        softness: f32,
    ) -> Result<Self, String> {
        if input.contains(&0)
            || output.contains(&0)
            || input[0] > size[0]
            || input[1] > size[1]
            || !softness.is_finite()
        {
            return Err(format!(
                "Invalid upscale geometry {input:?} in {size:?} to {output:?}"
            ));
        }
        let input_extent = size.map(|n| n as f32);
        let output_size = output.map(|n| n as f32);
        Ok(Self {
            input_extent,
            input_inverse: input_extent.map(f32::recip),
            input_size: input.map(|n| n as f32),
            output_inverse: output_size.map(f32::recip),
            softness: softness.clamp(0., 1.),
            method: method as u32,
            output_size,
        })
    }
}

/// Borrowed 2D lookup or dirt mask texture staged on the device for post processing.
#[derive(Clone, Copy, Debug)]
pub struct FRHIPostProcessTexture<'a> {
    pub digest: u64,
    pub extent: [u32; 2],
    pub srgb: bool,
    pub rgba: &'a [u8],
}

/// Borrowed R16G16B16A16F cubemap mip chain staged on the device for ambient IBL.
#[derive(Clone, Copy, Debug)]
pub struct FRHIPostProcessCube<'a> {
    pub digest: u64,
    pub size: u32,
    pub mips: &'a [Vec<u8>],
    pub color: [f32; 3],
}

/// Thresholded lens flare bokeh splat and burst layer parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHILensFlareParameters {
    pub intensity: f32,
    pub tint: [f32; 3],
    pub tints: [[f32; 4]; 8],
    pub bokeh_size: f32,
    pub threshold: f32,
    pub bokeh_shape: Option<u64>,
}

/// Camera-motion directional blur controls normalized against the target frame rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIMotionBlurParameters {
    pub amount: f32,
    pub max: f32,
    pub target_fps: i32,
    pub per_object_size: f32,
    pub time_scale: f32,
    pub clip_to_prev_clip: [[f32; 4]; 4],
    pub valid_history: bool,
}

/// Weighted BeforeTonemapping post-process material shader draw.
#[derive(Clone)]
pub struct FRHIPostProcessMaterialDraw {
    pub weight: f32,
    pub shader: std::sync::Arc<FRHIMaterialShader>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIEyeAdaptationParameters {
    pub upscale_method: EUpscaleMethod,
    pub upscale_softness: f32,
    pub editor_primitive_samples: u32,
    pub fxaa: Option<EFXAAQuality>,
    pub color_grading: FRHIColorGradingParameters,
    pub color_correction: FRHIColorCorrectionParameters,
    pub color_grading_lut: Option<u64>,
    pub scene_color_tint: [f32; 3],
    pub chromatic_aberration: [f32; 3],
    pub bloom_dirt_mask: Option<u64>,
    pub bloom_dirt_mask_tint: [f32; 3],
    pub compensation_curve: Option<FRHIExposureCompensationCurve>,
    pub compensation_settings: f32,
    pub bloom: FRHIBloomParameters,
    pub percentiles: [f32; 2],
    pub luminance: [f32; 2],
    pub log_range: [f32; 2],
    pub speed: [f32; 2],
    pub luminance_weights: [f32; 3],
    pub black_influence: f32,
    pub start_distance: f32,
    pub slopes: [f32; 2],
    pub force_target: bool,
    pub lens_flares: Option<FRHILensFlareParameters>,
    pub motion_blur: Option<FRHIMotionBlurParameters>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIExposureCompensationCurve {
    pub samples: [u16; 64],
    pub scale_bias: [f32; 2],
    pub luminance_max: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIBloomParameters {
    pub kernels: [[f32; 4]; 6],
    pub stages: usize,
    pub threshold: f32,
    pub filter_scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIFogParameters {
    pub volume: Option<FRHIVolumetricFog>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIVolumetricFog {
    pub temporal_reprojection: bool,
    pub jitter: bool,
    pub history_weight: f32,
    pub history_miss_supersample_count: u32,
    pub upsample_jitter: f32,
    pub start_distance: f32,
    pub uv_max: [f32; 2],
    pub filtering_quality: u32,
    pub grid: [u32; 3],
    pub z_params: [f32; 3],
    pub pixel_size: u32,
    pub distance: f32,
    pub fade_inverse: f32,
    pub albedo: [f32; 3],
    pub extinction: f32,
    pub emissive: [f32; 3],
    pub phase: f32,
}

/// Kernel controls shared by reflection reconstruction and history filtering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIReflectionDenoiserParameters {
    pub max_frames: f32,
    pub neighborhood_clamp_scale: f32,
    pub history_distance_threshold: f32,
    pub inverse_tonemap_range: f32,
    pub depth_weight_scale: f32,
    pub kernel_radius: f32,
    pub num_samples: u32,
    pub max_disocclusion_frames: f32,
    pub smooth_bias: f32,
    pub reconstruction_radius: f32,
    pub reconstruction_roughness_scale: f32,
    pub reconstruction_min_weight: f32,
}

impl FRHIReflectionDenoiserParameters {
    /// Check the dispatch bounds before placing shader arguments on a command list.
    pub fn validate(self) -> Result<(), String> {
        for (name, value) in [
            ("max frames", self.max_frames),
            ("clamp scale", self.neighborhood_clamp_scale),
            ("history threshold", self.history_distance_threshold),
            ("tonemap scale", self.inverse_tonemap_range),
            ("depth scale", self.depth_weight_scale),
            ("kernel radius", self.kernel_radius),
            ("disocclusion frames", self.max_disocclusion_frames),
            ("smooth bias", self.smooth_bias),
            ("reconstruction radius", self.reconstruction_radius),
            ("roughness scale", self.reconstruction_roughness_scale),
            ("minimum weight", self.reconstruction_min_weight),
        ] {
            if !value.is_finite() || value < 0. {
                return Err(format!("Invalid reflection {name}: {value}"));
            }
        }
        if self.num_samples > 1024
            || self.max_frames < 1.
            || self.max_disocclusion_frames > self.max_frames
        {
            return Err(format!("Invalid reflection sample budget: {self:?}"));
        }
        Ok(())
    }

    /// Pack the two denoiser dispatches without overwriting the previous exposure flag.
    pub fn filter_constants(self) -> [u32; 9] {
        [
            self.max_frames.to_bits(),
            self.neighborhood_clamp_scale.to_bits(),
            self.history_distance_threshold.to_bits(),
            self.inverse_tonemap_range.to_bits(),
            self.depth_weight_scale.to_bits(),
            self.kernel_radius.to_bits(),
            self.num_samples,
            self.max_disocclusion_frames.to_bits(),
            self.smooth_bias.to_bits(),
        ]
    }

    /// Reuse the leading words for the preceding reconstruction dispatch.
    pub fn reconstruction_constants(self) -> [u32; 4] {
        [
            self.reconstruction_radius.to_bits(),
            self.reconstruction_roughness_scale.to_bits(),
            self.reconstruction_min_weight.to_bits(),
            self.inverse_tonemap_range.to_bits(),
        ]
    }
}

/// Keep first-hit surface sampling independent of screen-space ray generation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIReflectionHardwareRayTracing {
    pub bias: f32,
    pub normal_bias: f32,
    pub pullback: f32,
    pub high_res_surface: bool,
    pub surface_cache_feedback: bool,
}

impl FRHIReflectionHardwareRayTracing {
    /// Bind the last four position words without disturbing foliage or feedback page counts.
    pub fn continuation_constants(self) -> Result<[u32; 4], String> {
        if ![self.bias, self.normal_bias, self.pullback]
            .into_iter()
            .all(f32::is_finite)
        {
            return Err(format!(
                "Non-finite reflection continuation settings {self:?}"
            ));
        }
        Ok([
            self.bias.to_bits(),
            self.normal_bias.to_bits(),
            self.pullback.to_bits(),
            u32::from(self.high_res_surface),
        ])
    }
}

/// Screen-space continuation settings for hardware misses beyond the near scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIDistantScreenTraceParameters {
    pub start_distance: f32,
    pub max_trace_distance: f32,
    pub depth_threshold: f32,
    pub step_offset_bias: f32,
}

impl FRHIDistantScreenTraceParameters {
    /// Validate the ray interval and jitter before submitting the reflection dispatch.
    pub fn is_valid(self) -> bool {
        self.start_distance.is_finite()
            && self.start_distance >= 0.
            && self.max_trace_distance.is_finite()
            && self.max_trace_distance > 0.
            && self.depth_threshold.is_finite()
            && self.depth_threshold >= 0.
            && self.step_offset_bias.is_finite()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIReflectionParameters {
    pub distant_screen_trace: Option<FRHIDistantScreenTraceParameters>,
    pub traversal: FRHILumenRayTracingSettings,
    pub hardware: FRHIReflectionHardwareRayTracing,
    pub denoiser: FRHIReflectionDenoiserParameters,
    pub sample_scene_color: bool,
    pub scene_color_relative_depth_thickness: f32,
    pub scene_color_normal_threshold: f32,
    pub world_trace_distance: f32,
    pub reconstruction_samples: u32,
    pub trace_factor: [u32; 2],
    pub temporal: bool,
    pub relative_depth_thickness: f32,
    pub screen_minimum_occupancy: u32,
    pub history_depth_thickness: f32,
    pub sampling_bias: f32,
    pub max_ray_intensity: f32,
    pub max_ray_directions: u32,
    pub contrast: f32,
    pub specular_scale: f32,
    pub max_roughness: f32,
    pub foliage_roughness: f32,
    pub fade_length: f32,
    pub intensity: f32,
    pub iterations: u32,
}

/// Size the three ray planes and the compacted continuation queues in units of uint2.
#[derive(Clone, Copy, Debug, Default)]
pub struct FRHIReflectionTraceLayout {
    pub extent: [u32; 2],
    pub groups: [u32; 2],
    pub bytes: usize,
}

impl FRHIReflectionTraceLayout {
    /// Round odd edges independently and reject addresses outside the shader index range.
    pub fn new(size: [u32; 2], downsample: bool) -> Result<Self, String> {
        Self::with_factor(size, if downsample { [2, 2] } else { [1, 1] })
    }

    /// Accept only the three tracing permutations present in the opaque shader.
    pub fn with_factor(size: [u32; 2], factor: [u32; 2]) -> Result<Self, String> {
        if !matches!(factor, [1, 1] | [2, 1] | [2, 2]) {
            return Err(format!("Unsupported reflection trace factor {factor:?}"));
        }
        let extent = [size[0].div_ceil(factor[0]), size[1].div_ceil(factor[1])];
        let groups = extent.map(|v| v.div_ceil(16));
        let planes = extent[0]
            .checked_mul(extent[1])
            .and_then(|v| v.checked_mul(3));
        let queues = groups[0]
            .checked_mul(groups[1])
            .and_then(|v| v.checked_mul(257));
        let bytes = planes
            .zip(queues)
            .and_then(|(a, b)| a.checked_add(b))
            .and_then(|n| (n as usize).checked_mul(size_of::<[u32; 2]>()))
            .filter(|&n| n != 0)
            .ok_or_else(|| format!("Invalid reflection trace grid {extent:?}"))?;
        Ok(Self {
            extent,
            groups,
            bytes,
        })
    }
}

/// Share previous clip X, Y and W and the previous cache origin in sixteen root constants.
#[repr(C, align(16))]
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    bytemuck::Pod,
    bytemuck::Zeroable,
    render_core::FShaderParameters,
)]
pub struct FRHIClipToPrevClip {
    pub rows: [[f32; 4]; 4],
}

impl FRHIClipToPrevClip {
    /// Omit the invariant clip Z column when both perspectives share a near plane.
    pub fn from_matrix(matrix: [[f32; 4]; 4], origin: [f32; 3]) -> Self {
        let mut rows = matrix.map(|[x, y, _, w]| [x, y, w, 0.]);
        for (row, component) in rows.iter_mut().zip(origin) {
            row[3] = component;
        }
        Self { rows }
    }

    /// Keep the stochastic sequence running on camera cuts without exposing stale transforms.
    pub fn for_frame(mut self, valid: bool, frame_index: u32) -> Self {
        if !valid {
            self = Self::default();
        }
        self.rows[3][3] = f32::from_bits(frame_index);
        self
    }

    /// The image of the horizontal clip axis cannot vanish in a nonsingular perspective.
    pub fn is_valid(&self) -> bool {
        self.rows[0][..3].iter().any(|&v| v != 0.)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FRHIProbeHistory {
    pub clip_to_prev_clip: FRHIClipToPrevClip,
    pub propagate_global_lighting_change: bool,
    pub recapture_sky: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ERHIProbeResolution {
    Low,
    #[default]
    Standard,
    High,
    Dense,
    Custom {
        directions: u8,
        spacing: u8,
    },
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct FRHIScreenProbeTraceParameters {
    pub traversal: u32,
    pub relative_depth_thickness: u32,
    pub history_depth_test_relative_thickness: u32,
    pub hair_bias: u32,
    pub relative_speed_threshold: u32,
}

impl FRHIScreenProbeTraceParameters {
    /// Preserve the membership of the screen pass when its input history is absent.
    pub fn for_history(self, history_valid: bool) -> u32 {
        if history_valid { self.traversal } else { 0 }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct FRHIProbeFilter {
    pub screen_trace: FRHIScreenProbeTraceParameters,
    pub stochastic: bool,
    pub history_fix: bool,
    pub history_frames: u32,

    pub horizon_constants: [u32; 6],
    pub occlusion_constants: [u32; 4],
    pub rough_specular_constants: [u32; 3],
    pub spatial_constants: [u32; 6],
    pub history_distance: [u32; 2],
    pub reprojection_constants: [u32; 6],
    pub repair_constants: [u32; 6],
}

impl FRHIProbeFilter {
    /// Keep interpolation and temporal settings above the directional atlas flags.
    pub fn flags(self) -> u32 {
        (u32::from(self.stochastic) << 11)
            | (u32::from(self.history_fix) << 12)
            | (self.history_frames.min(255) << 16)
    }
}

impl ERHIProbeResolution {
    /// Resolve the directional grid width independently from screen-space density.
    pub fn direction_width(self) -> u32 {
        match self {
            Self::Low => 4,
            Self::Standard => 8,
            Self::High | Self::Dense => 16,
            Self::Custom { directions, .. } => {
                u32::from(directions).clamp(4, 16).next_power_of_two()
            }
        }
    }

    /// Return the screen tile size in primary pixels.
    pub fn spacing(self) -> u32 {
        match self {
            Self::Dense => 8,
            Self::Custom { spacing, .. } => u32::from(spacing).clamp(4, 64).next_power_of_two(),
            _ => 16,
        }
    }
}

/// Device-independent R16G16 UNORM data for the environment BRDF lookup.
pub struct FPreintegratedGF {
    pub texels: Box<[[u8; 4]]>,
}

impl FPreintegratedGF {
    pub const EXTENT: [u32; 2] = [128, 32];
}

/// A linear 16-bit half-float lookup table such as the GGX LTC matrices.
pub struct FHalfFloatLut {
    pub extent: [u32; 2],
    pub texels: Box<[[u16; 4]]>,
}

/// Packed IES photometric light profile slices prepared for GPU texture array upload.
pub struct FIESProfileAtlas {
    pub extent: [u32; 2],
    pub slices: Vec<Box<[[u16; 4]]>>,
    pub digest: u64,
}

/// A linear two-component noise sequence stored in an RGBA8 texture.
pub struct FBlueNoiseTexture {
    pub extent: [u32; 2],
    pub texels: Box<[[u8; 4]]>,
}

/// Select one self-intersection path without changing ray purpose or instance visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ERHIAvoidSelfIntersectionsMode {
    Disabled,
    Retrace,
    AnyHit,
    Automatic,
}

/// Share immutable near-field controls across the direct, diffuse and reflection passes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRHILumenRayTracingSettings {
    pub mode: ERHIAvoidSelfIntersectionsMode,
    pub max_iterations: u32,
    pub mesh_section_visibility_test: bool,
    pub force_two_sided_shadows: bool,
    pub direct_shadow_bias: [f32; 2],
    pub skip_distances: [f32; 2],
    pub min_sample_distance: f32,
    pub surface_cache_depth_bias: f32,
    pub screen_probe_bias: [f32; 3],
}

impl Default for FRHILumenRayTracingSettings {
    /// Supply the renderer defaults for standalone RHI workloads.
    fn default() -> Self {
        Self {
            mode: ERHIAvoidSelfIntersectionsMode::Automatic,
            max_iterations: 8192,
            mesh_section_visibility_test: true,
            force_two_sided_shadows: false,
            direct_shadow_bias: [1., 1.],
            skip_distances: [5., 1.],
            min_sample_distance: 10.,
            surface_cache_depth_bias: 10.,
            screen_probe_bias: [0.1, 0.1, 8.],
        }
    }
}

impl FRHILumenRayTracingSettings {
    /// Choose the callback permutation only when explicitly selected or supported by the platform.
    pub fn traversal_word(self, inlined_callbacks: bool) -> Result<u32, String> {
        use ERHIAvoidSelfIntersectionsMode as Mode;
        let mode = match self.mode {
            Mode::Disabled => 0,
            Mode::Retrace => 1,
            Mode::AnyHit => 2,
            Mode::Automatic if inlined_callbacks => 2,
            Mode::Automatic => 1,
        };
        if self.max_iterations == 0 || self.max_iterations > 0x1fff_ffff {
            return Err(format!(
                "Lumen traversal limit {} does not fit the root constants",
                self.max_iterations
            ));
        }
        let force_opaque = u32::from(!self.mesh_section_visibility_test) << 29;
        Ok(self.max_iterations | force_opaque | (mode << 30))
    }
}

/// Cell displacement of the four camera-aligned clipmaps after world origin rebasing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRHIRadianceCacheHistory {
    pub clipmap_shift: [[i8; 3]; 4],
    pub global_lighting_change: bool,
}

impl FRHIRadianceCacheHistory {
    pub const GRID_RESOLUTION: u32 = 48;
    pub const NUM_CLIPMAPS: u32 = 4;

    /// Widen the single-precision base spacing before snapping world coordinates.
    fn cell_size(world_extent: f32, level: usize) -> f64 {
        f64::from(world_extent * 2. / Self::GRID_RESOLUTION as f32) * f64::from(1u32 << level)
    }

    /// Translate the center-aligned corners before narrowing to the shader's scalar format.
    pub fn translated_clipmaps(origin: [f64; 3], world_extent: f32) -> [[f32; 4]; 4] {
        std::array::from_fn(|level| {
            let spacing = Self::cell_size(world_extent, level);
            let half_size = f64::from(Self::GRID_RESOLUTION) * spacing * 0.5;
            let [x, y, z] = origin.map(|coordinate| {
                let snapped = (coordinate / spacing).floor() * spacing;
                (snapped - 0.5 * spacing - half_size - coordinate) as f32
            });
            [x, y, z, spacing as f32]
        })
    }

    /// Snap both origins independently before subtracting, including on negative boundaries.
    pub fn reproject(
        previous: [f64; 3],
        current: [f64; 3],
        world_extent: f32,
        global_lighting_change: bool,
    ) -> Self {
        let extent = Self::GRID_RESOLUTION as f64;
        let clipmap_shift = std::array::from_fn(|level| {
            let spacing = Self::cell_size(world_extent, level);
            std::array::from_fn(|axis| {
                let from = (previous[axis] / spacing).floor();
                let to = (current[axis] / spacing).floor();
                (from - to).clamp(-extent, extent) as i8
            })
        });
        Self {
            clipmap_shift,
            global_lighting_change,
        }
    }

    /// Transpose the signed cell shifts into one constant word per axis.
    pub fn packed_shifts(self) -> [u32; 3] {
        std::array::from_fn(|axis| {
            u32::from_le_bytes(self.clipmap_shift.map(|level| level[axis] as u8))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRHIRadianceCacheParameters {
    pub history: Option<FRHIRadianceCacheHistory>,
    pub clipmaps: [[f32; 4]; 4],
    pub reprojection_radius_scale: f32,
    pub traversal: FRHILumenRayTracingSettings,
    pub keep_frames: u32,
    pub force_full_update: bool,
    pub temporary_atlas_downsample_factor: u32,
    pub downsample_distance: f32,
    pub uniform_trace_tile_level: u32,
    pub spatial_filter: bool,
    pub max_hit_angle: f32,
    pub new_data_weight: f32,
}

impl FRHIRadianceCacheParameters {
    pub const ATLAS_RESOLUTION_IN_PROBES: u32 = 128;
    pub const MAX_NUM_PROBES: u32 =
        Self::ATLAS_RESOLUTION_IN_PROBES * Self::ATLAS_RESOLUTION_IN_PROBES;

    /// Round the atlas width to a power of two while retaining the requested texel capacity.
    pub fn probe_atlas_resolution_in_probes(requested: u32) -> [u32; 2] {
        let edge = requested.clamp(1, 1024);
        let width = edge.next_power_of_two();
        [width, (edge * edge).div_ceil(width)]
    }

    /// Reserve room for the quarter-cost traces and clamp each axis to the persistent atlas.
    pub fn temporary_atlas_size_in_probes(
        self,
        budget: u32,
        history_resized: bool,
        lighting_changed: bool,
    ) -> [u32; 2] {
        let side = Self::ATLAS_RESOLUTION_IN_PROBES;
        if history_resized || lighting_changed || self.force_full_update {
            return [side; 2];
        }
        let count = Self::MAX_NUM_PROBES
            .div_ceil(self.temporary_atlas_downsample_factor.clamp(1, 1024))
            .max(budget.saturating_mul(4));
        Self::probe_atlas_resolution_in_probes((count as f32).sqrt().floor() as u32)
            .map(|value| value.min(side))
    }
}

impl Default for FRHIRadianceCacheParameters {
    /// Set the registered probe lifetime and history controls for standalone views.
    fn default() -> Self {
        Self {
            keep_frames: 8,
            force_full_update: false,
            history: None,
            clipmaps: FRHIRadianceCacheHistory::translated_clipmaps([0.; 3], 2500.),
            reprojection_radius_scale: 1.5,
            temporary_atlas_downsample_factor: 6,
            downsample_distance: 4000.,
            uniform_trace_tile_level: 1,
            traversal: Default::default(),
            spatial_filter: true,
            max_hit_angle: 0.2,
            new_data_weight: 0.25,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ERHIScenePass {
    ShadowDepth,
    BasePass,
    Hzb,
    ScreenProbeGather,
    DeferredLighting,
    Reflections,
    Fog,
    Translucency,
    PostProcessing,
    DumpGpu,
    Primary,
}

#[derive(Clone, Copy)]
pub struct FRHISceneGraph {
    pub shadow_extent: Option<[u32; 2]>,
    pub extent: [u32; 2],
    pub deferred: bool,
    pub screen_probes: bool,
    pub reflections: bool,
    pub dump: bool,
}

pub type FBuildSceneGraph = fn(
    &mut render_core::render_graph_builder::FRDGBuilder<'_, ERHIScenePass>,
    FRHISceneGraph,
) -> Result<(), String>;

pub struct FRHIFrame<'a> {
    pub view_frame_index: u32,
    pub state_prev_view_info_is_read_only: bool,
    pub build_scene_graph: FBuildSceneGraph,
    pub radiance_cache: FRHIRadianceCacheParameters,
    pub blue_noise: Option<&'static FBlueNoiseTexture>,
    pub preintegrated_gf: Option<&'static FPreintegratedGF>,
    pub ggx_ltc_mat: Option<&'static FHalfFloatLut>,
    pub ggx_ltc_amp: Option<&'static FHalfFloatLut>,
    pub ies_atlas: Option<&'a FIESProfileAtlas>,
    pub color_grading_lut: Option<FRHIPostProcessTexture<'a>>,
    pub bloom_dirt_mask: Option<FRHIPostProcessTexture<'a>>,
    pub lens_flare_bokeh: Option<FRHIPostProcessTexture<'a>>,
    pub ambient_cubemaps: &'a [FRHIPostProcessCube<'a>],
    pub post_process_materials: &'a [FRHIPostProcessMaterialDraw],
    pub probe_history: Option<FRHIProbeHistory>,
    pub prev_transforms_reset: bool,
    pub radiance_probe_budget: u32,
    pub probe_filter: FRHIProbeFilter,
    pub probe_resolution: ERHIProbeResolution,
    pub width: u32,
    pub height: u32,
    pub screen_probes: bool,
    pub reflections: Option<FRHIReflectionParameters>,
    pub eye_adaptation: Option<FRHIEyeAdaptationParameters>,
    pub fog: Option<FRHIFogParameters>,
    pub primary_view: Option<[u32; 6]>,
    pub additional_views: &'a [FRHIView],
    pub wireframes: &'a [FRHIWireframe],
    pub base_pass: Option<&'a FRHIBasePass>,
    pub scene: &'a [u8],
    pub layout: &'a FRHISceneLayout<'a>,
    pub slate: &'a [u8],
    pub vertices: FVertexFactory,
    pub capture: bool,
}

#[derive(Debug, Copy, Clone)]
pub struct FGPUTimings {
    pub scene_upload_bytes: usize,
    pub geometry_upload_bytes: usize,
    pub slate_upload_bytes: usize,
    pub upload: std::time::Duration,
    pub base_pass: std::time::Duration,
    pub shadow_depth: std::time::Duration,
    pub shadow_faces: usize,
    pub cached_shadow_faces: usize,
    pub screen_trace_history: bool,
    pub probe_history: bool,
    pub reflection_history: bool,
    pub hardware_ray_tracing: bool,
    pub acceleration_structure_built: bool,
    pub probe_resolution: ERHIProbeResolution,
    pub visible_probes: usize,
    pub adaptive_probes: usize,
    pub reused_probes: usize,
    pub oldest_probe: u32,
    pub gather: std::time::Duration,
    pub filter: std::time::Duration,
    pub primary: std::time::Duration,
    pub reflections: std::time::Duration,
    pub composite: std::time::Duration,
    pub readback: std::time::Duration,
}

/// A fully resident RGBA8 mip chain shared across posed sections.
pub struct FRHIMeshTexture {
    pub extent: [u32; 2],
    pub levels: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ERHIMeshBlend {
    Opaque,
    Masked(f32),
    Translucent,
    DepthFade {
        distance: f32,
        translucent: bool,
    },
    SubUV {
        fade: Option<f32>,
        translucent: bool,
    },
    Additive,
}

pub struct FRHIParticleMaterial {
    pub auxiliary: Vec<std::sync::Arc<FRHIMeshTexture>>,
    pub cube: Option<std::sync::Arc<FRHIMeshTexture>>,
    pub constants: Vec<[f32; 4]>,
    pub refractive: bool,
}

impl FRHIParticleMaterial {
    /// Reserve spatial inputs only for expressions that consume the billboard basis or camera.
    pub fn parameter_stride(code: &[[f32; 4]]) -> usize {
        if code
            .iter()
            .any(|row| matches!(row[0] as u8, 40..=43 | 46 | 47))
        {
            5
        } else {
            1
        }
    }

    /// Check draw-relative parameter indexing and bound interpreter input sizes.
    pub fn validate(&self, count: u32) -> Result<(), String> {
        let [header, outputs, rest @ ..] = self.constants.as_slice() else {
            return Err("Missing particle material header".into());
        };
        let instructions = header[0] as usize;
        let code = rest
            .get(..instructions)
            .ok_or("Missing particle instructions")?;
        let stride = Self::parameter_stride(code);
        if !(1..=64).contains(&instructions)
            || ![0., 1.].contains(&(header[2] - if stride > 1 { 2. } else { 0. }))
            || self.auxiliary.len() > 5
            || instructions as f32 != header[0]
            || self.constants.len() > 1024
            || !count.is_multiple_of(6)
            || rest.len() != instructions + stride * (count as usize / 6)
        {
            return Err(format!(
                "Invalid particle layout: {} vectors, {count} indices",
                self.constants.len()
            ));
        }
        if self.constants.iter().flatten().any(|n| !n.is_finite())
            || outputs
                .iter()
                .any(|&v| v < 0. || v > header[0] || v.fract() != 0.)
            || self.refractive != (outputs[3] != 0.)
        {
            return Err("Invalid particle outputs or nonfinite constants".into());
        }
        for (slot, &[op, x, y, z]) in rest[..instructions].iter().enumerate() {
            let valid = |value: f32, bound: usize| {
                value >= 0. && value.fract() == 0. && value < bound as f32
            };
            let operand = |v| valid(v, slot);
            let supported = match op as u8 {
                0 | 12 | 29 | 39..=41 | 46 | 47 => true,
                3 => operand(x) && valid(y, 3) && valid(z, 3),
                4..=7 | 28 | 33 | 45 => operand(x) && operand(y),
                8 | 9 | 21..=25 | 32 | 42 | 43 => operand(x),
                10 | 27 | 34 => operand(x) && operand(y) && operand(z),
                11 | 14 => operand(x) && valid(y, 5) && valid(z, 1 + self.auxiliary.len()),
                44 => self.cube.is_some() && operand(x) && valid(y, 5),
                37 => valid(x, 5),
                38 => valid(x, 4),
                _ => false,
            };
            if op < 0. || op.fract() != 0. || !supported {
                return Err(format!(
                    "Invalid particle instruction {slot}: {op} {x} {y} {z}"
                ));
            }
        }
        Ok(())
    }
}

/// A contiguous range of triangle indices and its optional base color texture.
pub struct FRHIMeshSection {
    pub particle: Option<FRHIParticleMaterial>,
    pub blend: ERHIMeshBlend,
    pub first: u32,
    pub count: u32,
    pub texture: Option<std::sync::Arc<FRHIMeshTexture>>,
}

/// Reusable opaque scene geometry for a hardware mesh depth prepass.
#[derive(Clone)]
pub struct FRHIDepthStream {
    pub vertices: std::sync::Arc<[FSimpleElementVertex]>,
    pub indices: std::sync::Arc<[u32]>,
}

#[derive(Clone)]
pub struct FRHIMeshDepth {
    pub stationary: Option<FRHIDepthStream>,
    pub moving: Option<FRHIDepthStream>,
    pub transform: [[f32; 4]; 4],
}

/// Mutable geometry shared by scene proxies before freezing the frame for submission.
#[derive(Default)]
pub struct FRHIMeshBatch {
    pub vertices: Vec<FSimpleElementVertex>,
    pub indices: Vec<u32>,
    pub sections: Vec<FRHIMeshSection>,
}

/// A posed indexed surface with its own projection and unobscured window regions.
pub struct FRHIMeshPreview {
    pub sections: std::sync::Arc<[FRHIMeshSection]>,
    pub scene_depth: Option<FRHIMeshDepth>,
    pub rect: [i32; 4],
    pub regions: Vec<[i32; 4]>,
    pub vertices: std::sync::Arc<[FSimpleElementVertex]>,
    pub indices: std::sync::Arc<[u32]>,
    pub transform: [[f32; 4]; 4],
}

/// A Slate texture preview submitted in physical window coordinates.
pub struct FRHITexturePreview {
    pub extent: [u32; 2],
    pub rgba: std::sync::Arc<[u8]>,
    pub rect: [i32; 4],
    pub clip: [i32; 4],
    pub channel: Option<usize>,
}

pub trait FDynamicRHI {
    /// Request fresh temporal samples even when the primary camera has not moved.
    fn request_temporal_update(&mut self) -> Result<(), String> {
        Err("Temporal refresh is unavailable on this backend".into())
    }

    /// Arm a validation-only readback for the next presentation.
    fn request_history_sample(&mut self) -> Result<(), String>;

    /// Consume the history measurements once after the frame fence.
    fn take_history_sample(&mut self) -> Option<render_core::dump_gpu::FTemporalHistorySample>;

    /// Request GPU resource readback for the next submitted frame.
    fn dump_gpu(&mut self, _directory: std::path::PathBuf) -> Result<(), String> {
        Err("GPU dumps are unavailable on this backend".into())
    }

    /// Stage an optional depth-tested skeletal preview before presentation.
    fn set_mesh_preview(&mut self, request: Option<FRHIMeshPreview>) -> Result<(), String>;

    /// Check native GBuffer support before choosing the scene rendering path.
    fn supports_base_pass(&self) -> bool;

    /// Check whether the device can composite native simple element channel masks.
    fn supports_texture_preview(&self) -> bool;

    /// Replace the transient preview and reuse matching resident image data.
    fn set_texture_preview(&mut self, preview: Option<FRHITexturePreview>) -> Result<(), String>;

    /// Rasterize editor identifiers when the mounted engine shaders are available.
    fn hit_proxies(&mut self, pass: &FRHIHitProxyPass<'_>) -> Result<Option<Vec<u8>>, String>;

    /// Report hardware picking availability before assembling a scene batch.
    fn supports_hit_proxies(&self) -> bool;

    /// Enable timestamp queries on frames without a screenshot.
    fn set_gpu_timing(&mut self, enabled: bool);

    /// Return queue timings for the most recent profiled frame.
    fn gpu_timings(&self) -> Option<FGPUTimings>;

    /// Render the current scene and return a tightly packed BGRA capture on request.
    fn draw(&mut self, frame: FRHIFrame<'_>) -> Result<Option<Vec<u8>>, String>;
}

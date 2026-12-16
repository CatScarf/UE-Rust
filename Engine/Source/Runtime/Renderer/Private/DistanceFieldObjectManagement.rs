use crate::distance_field_streaming::{FDistanceFieldAssetId, FDistanceFieldSceneExtension};
use render_assets::distance_field_volume_data::{FDistanceFieldVolumeData, UNIQUE_DATA_BRICK_SIZE};
use std::array::from_fn;
use ue_core::box_sphere_bounds::FBoxSphereBounds;
use ue_core::transform::FTransform;
use ue_engine::scalability::FDistanceFieldObjectSettings;

type Vector = [f32; 3];
type Position = [f64; 3];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
#[repr(transparent)]
pub struct FGPUSceneInstanceIndex(pub u32);

#[derive(Clone, Copy, Debug, Default)]
pub struct FDistanceFieldObjectFlags {
    pub often_moving: bool,
    pub cast_shadow: bool,
    pub nanite: bool,
    pub emissive: bool,
    pub visible: bool,
    pub affect_indirect_while_hidden: bool,
}

impl FDistanceFieldObjectFlags {
    /// Pack the flags in the order consumed by LoadDFObjectBounds.
    fn encode(self) -> u32 {
        u32::from(self.often_moving)
            | u32::from(self.cast_shadow) << 1
            | u32::from(self.nanite) << 2
            | u32::from(self.emissive) << 3
            | u32::from(self.visible) << 4
            | u32::from(self.affect_indirect_while_hidden) << 5
    }
}

#[derive(Clone, Copy)]
pub struct FDistanceFieldObjectParameters {
    pub transform: FTransform,
    pub instance: FGPUSceneInstanceIndex,
    pub flags: FDistanceFieldObjectFlags,
    pub min_draw_distance: f32,
    pub max_cull_distance: f32,
    pub view_distance_scale: f32,
    pub self_shadow_bias: f32,
    pub surface_bias_expand: f32,
}

impl FDistanceFieldObjectParameters {
    /// Use the standard mesh surface bias and unrestricted draw range.
    pub fn new(instance: FGPUSceneInstanceIndex, transform: FTransform) -> Self {
        Self {
            transform,
            instance,
            flags: FDistanceFieldObjectFlags::default(),
            min_draw_distance: 0.,
            max_cull_distance: f32::MAX,
            view_distance_scale: 1.,
            self_shadow_bias: 0.,
            surface_bias_expand: 0.25,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FDistanceFieldObjectData {
    pub asset: FDistanceFieldAssetId,
    pub bounds: [[f32; 4]; 3],
    pub data: [[f32; 4]; 10],
}

impl FDistanceFieldObjectData {
    /// Keep the low translation residual until after subtracting the view origin.
    pub fn translated_center(&self, origin: Position) -> Vector {
        from_fn(|i| {
            let high = origin[i] as f32;
            let low = (origin[i] - f64::from(high)) as f32;
            (self.bounds[0][i] - high) + (self.bounds[1][i] - low)
        })
    }

    /// Apply the uploaded inverse affine matrix in the object's translated frame.
    pub fn world_to_volume(&self, point: Position) -> Vector {
        let local: Vector = from_fn(|i| (point[i] - f64::from(self.data[0][i])) as f32);
        from_fn(|i| {
            let [x, y, z, w] = self.data[1 + i];
            x * local[0] + y * local[1] + z * local[2] + w
        })
    }

    /// Reconstruct a world position with the high component restored in double precision.
    pub fn volume_to_world(&self, point: Vector) -> Position {
        from_fn(|i| {
            let [x, y, z, w] = self.data[6 + i];
            f64::from(x * point[0] + y * point[1] + z * point[2] + w) + f64::from(self.data[0][i])
        })
    }

    /// Bound the signed mesh volume independently of the display mesh's bounding sphere.
    fn mesh_bounds(source: &FDistanceFieldVolumeData) -> FBoxSphereBounds {
        let [min, max] = source.bounds();
        let origin = from_fn(|i| (f64::from(min[i]) + f64::from(max[i])) * 0.5);
        let box_extent: Position = from_fn(|i| (f64::from(max[i]) - f64::from(min[i])) * 0.5);
        FBoxSphereBounds {
            origin,
            box_extent,
            sphere_radius: box_extent.into_iter().map(|v| v * v).sum::<f64>().sqrt(),
        }
    }

    /// Convert the mesh-space bounds to normalized volume and translated shader coordinates.
    fn encode(
        asset: FDistanceFieldAssetId,
        source: &FDistanceFieldVolumeData,
        params: FDistanceFieldObjectParameters,
    ) -> Result<Option<Self>, String> {
        let transform = params.transform;
        if transform
            .scale
            .iter()
            .any(|s| s.abs() < f64::from(0.0001f32))
        {
            return Ok(None);
        }
        let local = Self::mesh_bounds(source);
        let world = local.transform_by(transform);
        let high = world.origin.map(|v| v as f32);
        let low = from_fn(|i| (world.origin[i] - f64::from(high[i])) as f32);
        let extent = world.box_extent.map(|v| v as f32);
        if !high.into_iter().chain(extent).all(f32::is_finite) {
            return Err(format!("Unrepresentable world bounds for {asset:?}"));
        }
        let row = |[x, y, z]: Vector, w: f32| [x, y, z, w];
        let max_draw = params.max_cull_distance.max(0.) * params.view_distance_scale;
        let bounds = [
            row(high, params.min_draw_distance.powi(2)),
            row(low, max_draw.powi(2)),
            row(extent, f32::from_bits(params.flags.encode())),
        ];
        let local_extent = local.box_extent.map(|x| x as f32);
        let local_to_volume = local_extent.into_iter().fold(0., f32::max).recip();
        let volume_extent = local_extent.map(|v| v * local_to_volume);
        let mut data = [[0.; 4]; 10];
        data[0] = row(high, 0.);
        let mut relative = transform;
        relative.translation = from_fn(|i| transform.translation[i] - f64::from(high[i]));
        let center = relative.position(local.origin);
        let inverse_translation = relative.inverse_position([0.; 3]);
        let mut scales = [0.; 3];
        for axis in 0..3 {
            let mut basis = [0.; 3];
            basis[axis] = 1.;
            let forward = transform.rotation.rotate(basis);
            let length = (transform.scale[axis] as f32) / local_to_volume;
            let column = forward.map(|v| v as f32 * length);
            scales[axis] = column.into_iter().map(|v| v * v).sum::<f32>().sqrt();
            for j in 0..3 {
                data[6 + j][axis] = column[j];
                data[1 + axis][j] = ((forward[j] / transform.scale[axis]) as f32) * local_to_volume;
            }
            data[6 + axis][3] = center[axis] as f32;
            data[1 + axis][3] =
                (inverse_translation[axis] as f32 - local.origin[axis] as f32) * local_to_volume;
        }
        let dims = source.mips()[0].indirection_dimensions;
        let bias_squared: f32 = (0..3)
            .map(|i| {
                (params.surface_bias_expand * volume_extent[i]
                    / (dims[i] * UNIQUE_DATA_BRICK_SIZE) as f32)
                    .powi(2)
            })
            .sum();
        let bias = bias_squared.sqrt();
        data[4] = row(
            volume_extent,
            if source.mostly_two_sided() {
                -bias
            } else {
                bias
            },
        );
        let reciprocal = scales.into_iter().fold(0., f32::max).recip();
        data[5] = [
            reciprocal,
            0.,
            (params.self_shadow_bias * reciprocal).max(1e-4).recip(),
            f32::from_bits(params.instance.0),
        ];
        data[9] = row(scales, f32::from_bits(asset.index()));
        Ok(Some(Self {
            asset,
            bounds,
            data,
        }))
    }
}

impl FDistanceFieldSceneExtension {
    /// Bind a live asset generation to the object bounds and data scatter streams.
    pub fn object_data(
        &self,
        asset: FDistanceFieldAssetId,
        params: FDistanceFieldObjectParameters,
    ) -> Result<Option<FDistanceFieldObjectData>, String> {
        let source = self
            .built_data(asset)
            .ok_or_else(|| format!("Stale mesh field {asset:?}"))?;
        FDistanceFieldObjectData::encode(asset, source, params)
            .map_err(|e| format!("Encode distance field {:?}: {e}", params.instance))
    }
}

impl FDistanceFieldSceneExtension {
    /// Test the oriented box before resolving a resident sparse mip for the nearest surface.
    pub fn distance_to_nearest_surface_for_object(
        &self,
        object: &FDistanceFieldObjectData,
        point: Position,
        limit: f32,
    ) -> Result<f32, String> {
        let local = object.world_to_volume(point);
        let extent = object.data[4];
        let scales = object.data[9];
        let gap: Vector = from_fn(|i| (local[i].abs() - extent[i]) * scales[i]);
        let outside = gap
            .into_iter()
            .map(|x| x.max(0.).powi(2))
            .sum::<f32>()
            .sqrt();
        let inside = gap[0].max(gap[1]).max(gap[2]).min(0.);
        let bounds_distance = outside + inside;
        if bounds_distance >= limit {
            return Ok(limit);
        }
        let sample = from_fn(|i| local[i].clamp(-extent[i], extent[i]));
        let distance = self
            .distance_to_mesh_surface(object.asset, sample)
            .map_err(|e| format!("Sample mesh field {:?} at {sample:?}: {e}", object.asset))?;
        let scale = scales[0].min(scales[1]).min(scales[2]);
        Ok((distance * scale + bounds_distance.max(0.)).max(bounds_distance))
    }
}

use crate::distance_field_streaming::FDistanceFieldStreamingView;
use crate::global_distance_field as gdf;
use ue_engine::mesh::FStaticMeshBatch;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
struct FDistanceFieldPrimitiveId(u64);

#[derive(Clone, Copy, PartialEq, Eq)]
struct FDistanceFieldPrimitiveKey {
    primitive: FDistanceFieldPrimitiveId,
    revision: u64,
    cast_shadow: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FDistanceFieldInstanceId {
    primitive: FDistanceFieldPrimitiveId,
    local: u32,
}

struct FRegisteredDistanceFieldObject {
    id: FDistanceFieldInstanceId,
    data: FDistanceFieldObjectData,
}

impl FDistanceFieldObjectData {
    /// Reconstruct the precise dirty volume from the split center and extent records.
    fn invalidation(self) -> gdf::FClipmapUpdateBounds {
        gdf::FClipmapUpdateBounds {
            center: from_fn(|axis| {
                f64::from(self.bounds[0][axis]) + f64::from(self.bounds[1][axis])
            }),
            extent: from_fn(|axis| f64::from(self.bounds[2][axis])),
            extend_by_influence: true,
        }
    }

    /// Invalidate the layer corresponding to the object's own mobility.
    fn dirty(self, changes: &mut [Vec<gdf::FClipmapUpdateBounds>; 2]) {
        let layer = (self.bounds[2][3].to_bits() & 1) as usize;
        changes[layer].push(self.invalidation());
    }

    /// Compare packed data bitwise so integer fields encoded as NaNs stay stable.
    fn same_geometry(&self, other: &Self) -> bool {
        self.asset == other.asset
            && self
                .bounds
                .iter()
                .chain(&self.data)
                .zip(other.bounds.iter().chain(&other.data))
                .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
    }
}

pub struct FDistanceFieldSceneData {
    scene: gdf::FGlobalDistanceFieldSceneId,
    object_settings: FDistanceFieldObjectSettings,
    fields: FDistanceFieldSceneExtension,
    primitives: Vec<FDistanceFieldPrimitiveKey>,
    instances: Vec<FDistanceFieldInstanceId>,
    objects: Vec<FDistanceFieldObjectData>,
    dirty: [Vec<gdf::FClipmapUpdateBounds>; 2],
    pub atlas: gdf::FGlobalDistanceFieldAtlas,
    pub stats: gdf::FGlobalDistanceFieldStats,
}

impl FDistanceFieldSceneData {
    /// Start with an empty resident prefix and no virtual page mappings.
    fn new(scene: gdf::FGlobalDistanceFieldSceneId) -> Result<Self, String> {
        let fields = FDistanceFieldSceneExtension::new(Default::default())
            .map_err(|e| format!("Initialize mesh field registry: {e}"))?;
        Ok(Self {
            scene,
            fields,
            primitives: Vec::new(),
            object_settings: Default::default(),
            instances: Vec::new(),
            objects: Vec::new(),
            dirty: Default::default(),
            atlas: Default::default(),
            stats: Default::default(),
        })
    }

    /// Resolve each source component once even if it contributes multiple material batches.
    fn register(
        &mut self,
        mesh: &ue_engine::mesh::FStaticMeshInstance,
        key: FDistanceFieldPrimitiveKey,
        ordinal: &mut u32,
        output: &mut Vec<FRegisteredDistanceFieldObject>,
    ) -> Result<(), String> {
        let mut sources = mesh.mesh_card_proxies().zip(mesh.mesh_card_bounds());
        for (range, bounds) in mesh.ray_tracing_component_bounds() {
            let admitted = self
                .object_settings
                .includes_bounds(range.len(), bounds.sphere_radius);
            for (index, ((mut proxy, opaque), (_, transform))) in range.zip(sources.by_ref()) {
                let instance = FGPUSceneInstanceIndex(*ordinal);
                *ordinal = ordinal
                    .checked_add(1)
                    .ok_or("Distance field instance overflow")?;
                proxy.cast_dynamic_shadow &= key.cast_shadow;
                if !admitted
                    || !opaque
                    || !proxy.needs_distance_field_scene_data(true)
                    || output.len() >= 1 << 24
                {
                    continue;
                }
                let Some(asset) = self
                    .fields
                    .add_instance(mesh, index)
                    .map_err(|e| format!("Register {} object {index}: {e}", mesh.package))?
                else {
                    continue;
                };
                let mut params = FDistanceFieldObjectParameters::new(instance, transform);
                params.min_draw_distance = proxy.min_draw_distance;
                params.max_cull_distance = proxy.max_draw_distance;
                params.view_distance_scale = self.object_settings.view_distance_scale();
                params.surface_bias_expand = self.object_settings.surface_bias_expand();
                params.self_shadow_bias = proxy.distance_field_self_shadow_bias.unwrap_or_default();
                params.flags = FDistanceFieldObjectFlags {
                    often_moving: proxy.often_moving,
                    visible: proxy.draw_in_game,
                    emissive: proxy.emissive_light_source,
                    affect_indirect_while_hidden: proxy.affect_indirect_lighting_while_hidden,
                    cast_shadow: proxy.cast_dynamic_shadow,
                    nanite: mesh.is_nanite_card_instance(index),
                };
                let Some(data) = self
                    .fields
                    .object_data(asset, params)
                    .map_err(|e| format!("Bind object {index} of {}: {e}", mesh.package))?
                else {
                    self.fields
                        .remove(asset)
                        .map_err(|e| format!("Release singular instance: {e}"))?;
                    continue;
                };
                let local =
                    u32::try_from(index).map_err(|e| format!("Mesh field slot {index}: {e}"))?;
                output.push(FRegisteredDistanceFieldObject {
                    id: FDistanceFieldInstanceId {
                        primitive: key.primitive,
                        local,
                    },
                    data,
                });
            }
        }
        Ok(())
    }

    /// Keep old asset references alive until the replacement set has acquired its handles.
    fn gather<'a>(
        &mut self,
        batches: impl Iterator<Item = (FStaticMeshBatch<'a>, bool)>,
    ) -> Result<(), String> {
        let mut selected = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (batch, cast_shadow) in batches {
            if batch.is_empty() || batch.is_transient() {
                continue;
            }
            let primitive = FDistanceFieldPrimitiveId(batch.mesh.render_id());
            if seen.insert(primitive) {
                let key = FDistanceFieldPrimitiveKey {
                    primitive,
                    revision: batch.mesh.position_revision(),
                    cast_shadow,
                };
                selected.push((key, batch.mesh));
            }
        }
        if selected.iter().map(|(k, _)| k).eq(&self.primitives) {
            return Ok(());
        }
        let mut next = Vec::new();
        let mut ordinal = 0;
        for &(key, mesh) in &selected {
            self.register(mesh, key, &mut ordinal, &mut next)
                .map_err(|e| format!("Collect distance field geometry: {e}"))?;
        }
        let mut previous = self
            .instances
            .iter()
            .copied()
            .zip(self.objects.iter().copied())
            .collect::<std::collections::HashMap<_, _>>();
        let old_order = std::mem::take(&mut self.instances);
        self.instances.reserve(next.len());
        self.objects.clear();
        self.primitives.clear();
        self.primitives
            .extend(selected.into_iter().map(|(key, _)| key));
        for entry in next {
            if let Some(old) = previous.remove(&entry.id) {
                if !old.same_geometry(&entry.data) {
                    old.dirty(&mut self.dirty);
                    entry.data.dirty(&mut self.dirty);
                }
                self.fields
                    .remove(old.asset)
                    .map_err(|e| format!("Release previous object: {e}"))?;
            } else {
                entry.data.dirty(&mut self.dirty);
            }
            self.instances.push(entry.id);
            self.objects.push(entry.data);
        }
        for id in old_order {
            let Some(old) = previous.remove(&id) else {
                continue;
            };
            old.dirty(&mut self.dirty);
            self.fields
                .remove(old.asset)
                .map_err(|e| format!("Retire removed object: {e}"))?;
        }
        Ok(())
    }

    /// Dirty all instances of a mesh when the resident mip prefix changes.
    fn stream(&mut self, view: FDistanceFieldStreamingView) -> Result<bool, String> {
        let requests = self
            .fields
            .generate_streaming_requests(&[view], &self.objects);
        let changes = self
            .fields
            .update_distance_field_atlas(&requests)
            .map_err(|e| format!("Update sparse distance field atlas: {e}"))?;
        if !changes.assets.is_empty() {
            let changed = changes
                .assets
                .iter()
                .map(|(base, _)| base / render_assets::distance_field_volume_data::NUM_MIPS as u32)
                .collect::<std::collections::HashSet<_>>();
            for object in &self.objects {
                if changed.contains(&object.asset.index()) {
                    object.dirty(&mut self.dirty)
                }
            }
        }
        Ok(self.fields.has_pending_streaming())
    }

    /// Advance the mesh stream and both global cache layers as a single view update.
    pub(crate) fn update<'a>(
        storage: &mut Option<Box<Self>>,
        state: &mut gdf::FPersistentGlobalDistanceFieldData,
        input: gdf::FGlobalDistanceFieldUpdate<'_>,
        batches: impl Iterator<Item = (FStaticMeshBatch<'a>, bool)>,
    ) -> Result<(), String> {
        let object_settings = input.settings.global_distance_field.object_settings();
        let compatible =
            |data: &Self| data.scene == input.scene && data.object_settings == object_settings;
        if storage.as_deref().is_some_and(compatible)
            && state.has_updated(input.frame)
            && !input.force_full
            && !input.force_streaming
        {
            return Ok(());
        }
        let previous = storage.take().filter(|data| compatible(data));
        let force_full = previous.is_none() || input.force_full;
        let mut data = match previous {
            Some(data) => data,
            None => Box::new(
                Self::new(input.scene).map_err(|e| format!("Create distance field scene: {e}"))?,
            ),
        };
        for changes in &mut data.dirty {
            changes.clear()
        }
        data.object_settings = object_settings;
        data.gather(batches)
            .map_err(|e| format!("Refresh field objects: {e}"))?;
        let view = FDistanceFieldStreamingView::lumen(input.origin, input.settings);
        let pending_mesh_streaming = data
            .stream(view)
            .map_err(|e| format!("Stream mesh fields: {e}"))?;
        let modified = data.dirty.each_ref().map(Vec::as_slice);
        state
            .update(gdf::FGlobalDistanceFieldUpdate {
                modified,
                pending_mesh_streaming,
                force_full,
                ..input
            })
            .map_err(|e| format!("Schedule global clipmaps: {e}"))?;
        data.stats = data
            .atlas
            .update(state, &data.fields, &data.objects)
            .map_err(|e| format!("Composite global clipmaps: {e}"))?;
        let mut pending = data.stats.streaming_mask;
        while pending != 0 {
            let level = pending.trailing_zeros();
            state
                .notify_mesh_streaming(level, true)
                .map_err(|e| format!("Flag streamed field {level}: {e}"))?;
            pending &= pending - 1;
        }
        *storage = Some(data);
        Ok(())
    }
}

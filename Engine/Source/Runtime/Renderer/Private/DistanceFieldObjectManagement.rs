use crate::distance_field_streaming::{FDistanceFieldAssetId, FDistanceFieldSceneExtension};
use render_assets::distance_field_volume_data::{FDistanceFieldVolumeData, UNIQUE_DATA_BRICK_SIZE};
use std::array::from_fn;
use ue_core::box_sphere_bounds::FBoxSphereBounds;
use ue_core::transform::FTransform;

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

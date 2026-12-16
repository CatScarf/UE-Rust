use super::mesh_representation_common::{self as common, FEmbreeScene, Face, Vector};
use render_assets::distance_field_volume_data::{
    self as df, MAX_INDIRECTION_DIMENSION, UNIQUE_DATA_BRICK_SIZE,
};
pub use render_assets::distance_field_volume_data::{
    FDistanceFieldVolumeData, FSparseDistanceFieldMip,
};
use std::array::from_fn;

#[derive(Clone, Copy, Debug)]
pub struct FDistanceFieldBounds {
    pub local_space_mesh_bounds: [Vector; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct FDistanceFieldBuildSettings {
    pub voxel_density: f32,
    pub max_per_mesh_resolution: u32,
    pub resolution_scale: f32,
}

impl Default for FDistanceFieldBuildSettings {
    /// Select the default distance field density and per-axis resolution cap.
    fn default() -> Self {
        Self {
            voxel_density: 0.2,
            max_per_mesh_resolution: 256,
            resolution_scale: 1.,
        }
    }
}

impl FDistanceFieldBuildSettings {
    /// Allow the full resolution budget only for an explicitly raised build scale.
    fn max_blocks(self) -> u32 {
        let limit = if self.resolution_scale <= 1. {
            self.max_per_mesh_resolution / 2
        } else {
            self.max_per_mesh_resolution
        };
        (limit.saturating_add(UNIQUE_DATA_BRICK_SIZE / 2) / UNIQUE_DATA_BRICK_SIZE)
            .clamp(1, MAX_INDIRECTION_DIMENSION - 1)
    }

    /// Derive the local bounds consumed by mesh card clustering before volume mip borders.
    pub fn build_bounds(
        self,
        [low, high]: [Vector; 2],
        mostly_two_sided: bool,
    ) -> Result<Option<FDistanceFieldBounds>, String> {
        let density = self.voxel_density * self.resolution_scale;
        if !density.is_finite() || self.voxel_density <= 0. || self.max_per_mesh_resolution == 0 {
            return Err(format!("Invalid distance field settings {self:?}"));
        }
        if self.resolution_scale <= 0. {
            return Ok(None);
        }
        let center: Vector = from_fn(|i| (low[i] + high[i]) * 0.5);
        let extent: Vector = from_fn(|i| ((high[i] - low[i]) * 0.5).max(1.));
        let mut min: Vector = from_fn(|i| center[i] - extent[i]);
        let mut max: Vector = from_fn(|i| center[i] + extent[i]);
        if mostly_two_sided {
            let blocks = self.max_blocks();
            let scale = density / UNIQUE_DATA_BRICK_SIZE as f32;
            for i in 0..3 {
                let size = max[i] - min[i];
                let dim = ((size * scale).round() as u32).clamp(1, blocks);
                // The two quarter-voxel borders truncate to zero in the integer brick extent.
                let texel = size / (dim * UNIQUE_DATA_BRICK_SIZE) as f32;
                min[i] -= texel;
                max[i] += texel;
            }
        }
        if (0..3).any(|i| low[i] > high[i] || !min[i].is_finite() || !max[i].is_finite()) {
            return Err("Invalid distance field source bounds".into());
        }
        Ok(Some(FDistanceFieldBounds {
            local_space_mesh_bounds: [min, max],
        }))
    }
}

type Position = [f64; 3];

/// Evaluate the three oriented half spaces in double precision before casting the closest point.
fn closest_point_on_triangle_to_point(query: Vector, face: Face) -> Vector {
    let p = query.map(f64::from);
    let [a, b, c] = face.map(|v| v.map(f64::from));
    let sub = |u: Position, v: Position| -> Position { from_fn(|i| u[i] - v[i]) };
    let dot = |a: Position, b: Position| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross =
        |[x, y, z]: Position, [u, v, w]: Position| [y * w - z * v, z * u - x * w, x * v - y * u];
    let ba = sub(a, b);
    let ac = sub(c, a);
    let cb = sub(b, c);
    let normal = cross(ba, cb);
    let mut mask = 0;
    for (i, (base, edge)) in [(b, ba), (a, ac), (c, cb)].into_iter().enumerate() {
        let plane = cross(normal, edge);
        if dot(plane, p) - dot(plane, base) > 0. {
            mask |= 1 << i
        }
    }
    let segment = |base: Position, end: Position| {
        let axis = sub(end, base);
        let numerator = dot(sub(p, base), axis);
        let divisor = dot(axis, axis);
        if numerator <= 0. {
            base
        } else if numerator >= divisor {
            end
        } else {
            from_fn(|i| base[i] + axis[i] * (numerator / divisor))
        }
    };
    match mask {
        0 => {
            let n = cross(sub(b, a), sub(c, a));
            let scale = dot(n, n).sqrt().recip();
            let n = n.map(|v| v * scale);
            let signed = dot(n, p) - dot(n, a);
            from_fn(|i| p[i] - n[i] * signed)
        }
        1 => segment(b, a),
        2 => segment(a, c),
        3 => a,
        4 => segment(b, c),
        5 => b,
        6 => c,
        _ => p,
    }
    .map(|v| v as f32)
}

/// Build independent positive and negative strata with one continuous random stream.
fn sample_directions() -> Vec<Vector> {
    let mut seed = 0u32;
    let mut random = || {
        seed = seed.wrapping_mul(196314165).wrapping_add(907633515);
        f32::from_bits(0x3f800000 | (seed >> 9)) - 1.
    };
    let mut directions = common::generate_stratified_uniform_hemisphere_samples(49, &mut random);
    let opposite = common::generate_stratified_uniform_hemisphere_samples(49, random);
    directions.extend(opposite.into_iter().map(|[x, y, z]| [x, y, -z]));
    directions
}

struct FSparseMeshDistanceFieldAsyncTask<'a> {
    scene: &'a FEmbreeScene<'a>,
    directions: &'a [Vector],
    volume_bounds: [Position; 2],
    brick_size: Position,
    voxel_size: Position,
    trace_distance: f32,
    local_to_volume: f32,
    mip: FSparseDistanceFieldMip,
}

impl<'a> FSparseMeshDistanceFieldAsyncTask<'a> {
    /// Expand by one gradient voxel and derive the narrow band from the voxel diagonal.
    fn new(
        scene: &'a FEmbreeScene<'a>,
        directions: &'a [Vector],
        bounds: [Vector; 2],
        dimensions: [u32; 3],
    ) -> Result<Self, String> {
        let [low, high] = bounds;
        let size: Vector = from_fn(|i| high[i] - low[i]);
        let half = size.map(|v| v * 0.5);
        let local_to_volume = half.into_iter().fold(0., f32::max).recip();
        let voxels = dimensions.map(|d| d * UNIQUE_DATA_BRICK_SIZE);
        let interior = voxels.map(|v| v - 2 * df::MESH_DISTANCE_FIELD_OBJECT_BORDER);
        let border: Vector = from_fn(|i| size[i] / interior[i] as f32);
        let min: Vector = from_fn(|i| low[i] - border[i]);
        let max: Vector = from_fn(|i| high[i] + border[i]);
        let spacing: Vector = from_fn(|i| {
            (max[i] - min[i]) / dimensions[i] as f32 * local_to_volume
                / UNIQUE_DATA_BRICK_SIZE as f32
        });
        let band = common::dot(spacing, spacing).sqrt() * df::BAND_SIZE_IN_VOXELS;
        let trace_distance = band / local_to_volume;
        if !trace_distance.is_finite() || trace_distance <= 0. || spacing.iter().any(|v| *v <= 0.) {
            return Err(format!(
                "Invalid distance field spacing {spacing:?} for {bounds:?}"
            ));
        }
        let extent = half.map(|v| v * local_to_volume);
        let scale: Vector = from_fn(|i| (interior[i] as f32 / voxels[i] as f32) / (2. * extent[i]));
        let add = from_fn(|i| {
            extent[i] * scale[i] + df::MESH_DISTANCE_FIELD_OBJECT_BORDER as f32 / voxels[i] as f32
        });
        let volume_bounds = [min, max].map(|v| v.map(f64::from));
        let brick_size: Position =
            from_fn(|i| (volume_bounds[1][i] - volume_bounds[0][i]) / f64::from(dimensions[i]));
        let mip = FSparseDistanceFieldMip {
            indirection_dimensions: dimensions,
            distance_field_to_volume_scale_bias: [2. * band, -band],
            volume_to_virtual_uv_scale: scale,
            volume_to_virtual_uv_add: add,
            ..Default::default()
        };
        Ok(Self {
            scene,
            directions,
            volume_bounds,
            brick_size,
            voxel_size: brick_size.map(|v| v / f64::from(UNIQUE_DATA_BRICK_SIZE)),
            local_to_volume,
            trace_distance,
            mip,
        })
    }

    /// Count reverse-facing first hits among all finite rays, ignoring two-sided blockers for the sign.
    fn inside(&self, point: Position) -> bool {
        let mut back = 0;
        let pullback = f64::from(1e-4f32 * self.trace_distance);
        for &unit in self.directions {
            let origin = from_fn(|i| (point[i] - pullback * f64::from(unit[i])) as f32);
            let ray = from_fn(|i| {
                let end = point[i] + f64::from(unit[i]) * f64::from(self.trace_distance);
                (end - point[i]) as f32
            });
            if let Some(hit) = self
                .scene
                .trace_range(origin, ray, 0., 1f32.next_up(), usize::MAX)
                && !hit.two_sided
                && unit
                    .into_iter()
                    .zip(hit.normal)
                    .map(|(x, y)| f64::from(x) * f64::from(y))
                    .sum::<f64>()
                    > 0.
            {
                back += 1;
            }
        }
        back * 4 > self.directions.len()
    }

    /// Shrink the search sphere with exact nearest points and quantize to an unsigned G8 texel.
    fn texel(&self, position: Position) -> u8 {
        let query = position.map(|x| x as f32);
        let nearest = self.scene.point_query(query, self.trace_distance, |face| {
            let closest = closest_point_on_triangle_to_point(query, face);
            let delta = from_fn(|i| closest[i] - query[i]);
            common::dot(delta, delta)
        });
        let Some(distance) = nearest else {
            return u8::MAX;
        };
        let signed = if self.inside(position) {
            -distance
        } else {
            distance
        };
        let [scale, bias] = self.mip.distance_field_to_volume_scale_bias;
        let normalized = (signed * self.local_to_volume - bias) / scale;
        (normalized * 255. + 0.5).floor().clamp(0., 255.) as u8
    }

    /// Store one extra plane on each positive face for trilinear filtering.
    fn brick(&self, index: usize) -> Option<[u8; df::BRICK_BYTES]> {
        let [w, h, _] = self.mip.indirection_dimensions.map(|d| d as usize);
        let coord = [index % w, (index / w) % h, index / (w * h)];
        let base: Position =
            from_fn(|i| self.volume_bounds[0][i] + coord[i] as f64 * self.brick_size[i]);
        let mut bytes = [0; df::BRICK_BYTES];
        let mut min = 255;
        let mut max = 0;
        for (i, sample) in bytes.iter_mut().enumerate() {
            let n = df::BRICK_SIZE;
            let voxel = [i % n, (i / n) % n, i / (n * n)];
            let point = from_fn(|j| base[j] + voxel[j] as f64 * self.voxel_size[j]);
            *sample = self.texel(point);
            min = min.min(*sample);
            max = max.max(*sample);
        }
        (min < 255 && max > 0).then_some(bytes)
    }

    /// Preserve X-major task order while compacting only nonsaturated bricks.
    fn build(&self, bytes: &mut Vec<u8>) -> Result<FSparseDistanceFieldMip, String> {
        let n = self
            .mip
            .table_entries()
            .map_err(|e| format!("Size sparse brick work: {e}"))?;
        let start = bytes.len();
        let table_size = n.checked_mul(4).ok_or("Indirection allocation overflow")?;
        let end = start
            .checked_add(table_size)
            .ok_or("Distance field span overflow")?;
        if end > i32::MAX as usize {
            return Err(format!("Indirection table exceeds array limit at {end}"));
        }
        bytes
            .try_reserve_exact(table_size)
            .map_err(|e| format!("Allocate {n} brick indices: {e}"))?;
        bytes.resize(end, 255);
        let mut count = 0u32;
        for begin in (0..n).step_by(512) {
            let length = (n - begin).min(512);
            let mut results = vec![None; length];
            self.run_batch(begin, &mut results)
                .map_err(|e| format!("Trace bricks at {begin}: {e}"))?;
            for (index, result) in results.iter().enumerate() {
                let Some(brick) = result else { continue };
                if bytes.len() > i32::MAX as usize - df::BRICK_BYTES {
                    return Err("Distance field brick stream exceeds array limit".into());
                }
                let offset = start + (begin + index) * 4;
                bytes[offset..offset + 4].copy_from_slice(&count.to_le_bytes());
                bytes
                    .try_reserve(df::BRICK_BYTES)
                    .map_err(|e| format!("Expand brick stream: {e}"))?;
                bytes.extend_from_slice(brick);
                count += 1;
            }
        }
        Ok(FSparseDistanceFieldMip {
            num_distance_field_bricks: count,
            ..self.mip
        })
    }

    /// Keep the parallel staging footprint bounded independently of the mesh resolution.
    fn run_batch(
        &self,
        begin: usize,
        results: &mut [Option<[u8; df::BRICK_BYTES]>],
    ) -> Result<(), String> {
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(results.len());
        if workers == 1 {
            for (offset, slot) in results.iter_mut().enumerate() {
                *slot = self.brick(begin + offset)
            }
            return Ok(());
        }
        let chunk = results.len().div_ceil(workers);
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for (group, slots) in results.chunks_mut(chunk).enumerate() {
                let task = std::thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        for (i, out) in slots.iter_mut().enumerate() {
                            *out = self.brick(begin + group * chunk + i)
                        }
                    })
                    .map_err(|e| format!("Spawn distance field worker {group}: {e}"))?;
                handles.push(task);
            }
            for task in handles {
                task.join().map_err(|_| "Distance field worker panicked")?;
            }
            Ok(())
        })
    }
}

impl FDistanceFieldBuildSettings {
    /// Generate independent mip fields from mesh-space triangles and shared source bounds.
    pub fn generate_signed_distance_field_volume_data(
        self,
        bounds: [Vector; 2],
        faces: &[Face],
        two_sided: &[bool],
        opaque: &[bool],
    ) -> Result<Option<FDistanceFieldVolumeData>, String> {
        if !two_sided.is_empty() && two_sided.len() != faces.len() {
            return Err(format!(
                "Distance field has {} triangles but {} flags",
                faces.len(),
                two_sided.len()
            ));
        }
        if faces.is_empty() || self.resolution_scale <= 0. {
            return Ok(None);
        }
        if !faces.iter().flatten().flatten().all(|v| v.is_finite()) {
            return Err("Non-finite distance field geometry".into());
        }
        if !opaque.is_empty() && opaque.len() != faces.len() {
            return Err(format!(
                "Expected {} distance field masks, got {}",
                faces.len(),
                opaque.len()
            ));
        }
        let mut scene = FEmbreeScene::new(faces, two_sided);
        if !scene.retain_distance_field_triangles(opaque) {
            return Ok(None);
        }
        let Some(layout) = self
            .build_bounds(bounds, scene.mostly_two_sided)
            .map_err(|e| format!("Distance field mesh bounds: {e}"))?
        else {
            return Ok(None);
        };
        let [min, max] = layout.local_space_mesh_bounds;
        let density = self.voxel_density * self.resolution_scale;
        let dims: [u32; 3] = from_fn(|i| {
            (((max[i] - min[i]) * density / UNIQUE_DATA_BRICK_SIZE as f32).round() as u32)
                .clamp(1, self.max_blocks())
        });
        let directions = sample_directions();
        let mut mips = [FSparseDistanceFieldMip::default(); df::NUM_MIPS];
        let mut resident = Vec::new();
        let mut streamed = Vec::new();
        for (level, mip) in mips.iter_mut().enumerate() {
            let dimensions = dims.map(|d| d.div_ceil(1 << level));
            let task =
                FSparseMeshDistanceFieldAsyncTask::new(&scene, &directions, [min, max], dimensions)
                    .map_err(|e| format!("Set up distance field mip {level}: {e}"))?;
            if level == df::NUM_MIPS - 1 {
                *mip = task
                    .build(&mut resident)
                    .map_err(|e| format!("Build resident mip: {e}"))?;
            } else {
                let offset = streamed.len();
                *mip = task
                    .build(&mut streamed)
                    .map_err(|e| format!("Build streamable mip {level}: {e}"))?;
                mip.bulk_offset =
                    u32::try_from(offset).map_err(|e| format!("Offset for mip {level}: {e}"))?;
                mip.bulk_size = u32::try_from(streamed.len() - offset)
                    .map_err(|e| format!("Size for mip {level}: {e}"))?;
            }
        }
        FDistanceFieldVolumeData::from_parts(
            [min, max],
            scene.mostly_two_sided,
            mips,
            resident,
            streamed,
        )
        .map(Some)
        .map_err(|e| format!("Assemble sparse volume: {e}"))
    }
}

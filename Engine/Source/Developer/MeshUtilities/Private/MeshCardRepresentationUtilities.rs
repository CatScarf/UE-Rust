#[path = "MeshDistanceFieldUtilities.rs"]
pub mod mesh_distance_field_utilities;
pub use mesh_distance_field_utilities::FDistanceFieldBuildSettings;
#[path = "MeshRepresentationCommon.rs"]
mod mesh_representation_common;
use mesh_representation_common::{FEmbreeScene, Face, Vector, dot};
use render_assets::mesh_card_representation::{
    FCardRepresentationData, FLumenCardBuildData, FLumenCardOBBf, FMeshCardsBuildData,
};
use std::array::from_fn;

const NUM_SURFEL_SAMPLES: u32 = 32;
const MIN_CLUSTER_COVERAGE: f32 = 15.;

#[derive(Clone, Copy, Debug)]
pub struct FClusteringParams {
    pub max_lumen_mesh_cards: usize,
    pub min_density: f32,
    pub normal_threshold: f32,
}

#[derive(Clone, Copy)]
struct FAxisAlignedDirectionBasis {
    axes: [usize; 3],
    direction: Vector,
    offset: Vector,
    volume_size: [i32; 3],
    voxel_size: f32,
}

impl FAxisAlignedDirectionBasis {
    /// Construct a signed depth axis and two positive projection axes.
    fn new(index: usize, size: [i32; 3], center: Vector, voxel_size: f32) -> Self {
        let axes = [[1, 2, 0], [0, 2, 1], [0, 1, 2]][index / 2];
        let depth = axes[2];
        let mut direction = [0.; 3];
        direction[depth] = if index & 1 == 0 { 1. } else { -1. };
        let extent: Vector = from_fn(|i| size[i] as f32 * voxel_size * 0.5);
        let mut offset = from_fn(|i| center[i] - extent[i]);
        if index & 1 != 0 {
            offset[depth] = center[depth] + extent[depth];
        }
        Self {
            axes,
            direction,
            offset,
            volume_size: axes.map(|i| size[i]),
            voxel_size,
        }
    }

    /// Move a projection-space point back into the static mesh frame.
    fn position(&self, [u, v, w]: Vector) -> Vector {
        let [x, y, z] = self.axes;
        let mut point = self.offset;
        point[x] += u;
        point[y] += v;
        point[z] += w * self.direction[z];
        point
    }

    /// Transform the expanded bounds into the column frame before clipping cards.
    fn local_bounds(&self, bounds: [Vector; 2]) -> [Vector; 2] {
        let [x, y, z] = self.axes;
        let project = |p: Vector| {
            [
                p[x] - self.offset[x],
                p[y] - self.offset[y],
                (p[z] - self.offset[z]) * self.direction[z],
            ]
        };
        let [a, b] = bounds.map(project);
        [
            [a[0], a[1], a[2].min(b[2]) - 10.],
            [b[0], b[1], a[2].max(b[2]) + 10.],
        ]
    }

    /// Project one jittered column ray from two voxels outside the grid.
    fn trace_column(
        &self,
        context: &FGenerateCardMeshContext<'_>,
        cell: [i32; 2],
        sample: u32,
        out: &mut Vec<FSurfelSample>,
    ) {
        let jitter_x = (sample as f32 + 0.5) / NUM_SURFEL_SAMPLES as f32;
        let jitter_y = (f64::from(sample.reverse_bits()) / 4294967296.) as f32;
        let offset = 2. * self.voxel_size;
        let origin = self.position([
            (cell[0] as f32 + jitter_x) * self.voxel_size,
            (cell[1] as f32 + jitter_y) * self.voxel_size,
            -offset,
        ]);
        let depth = self.volume_size[2];
        let mut previous = -2;
        let mut skip = usize::MAX;
        let mut near = 0.;
        while previous + 1 < depth {
            let Some(hit) = context.scene.trace(origin, self.direction, near, skip) else {
                break;
            };
            let z = (((hit.distance - offset) / self.voxel_size) as i32).clamp(0, depth - 1);
            let mut normal = hit.normal;
            let mut projection = -dot(self.direction, normal);
            if projection < 0. && hit.two_sided {
                normal = normal.map(|v| -v);
                projection = -projection;
            }
            if projection >= context.params.normal_threshold && z > previous + 1 {
                out.push(FSurfelSample {
                    position: from_fn(|i| origin[i] + self.direction[i] * hit.distance),
                    normal,
                    cell_z: z,
                    min_ray_z: (previous + 1).max(0),
                });
            }
            previous = z;
            let next = offset + (previous + 1) as f32 * self.voxel_size;
            near = next.max(hit.distance.max(near)).next_up();
            skip = hit.prim_id;
        }
    }

    /// Accumulate columns in raster order with a single reusable sample array.
    fn generate_surfels(&self, context: &FGenerateCardMeshContext<'_>) -> Vec<FSurfel> {
        let mut samples = Vec::with_capacity(NUM_SURFEL_SAMPLES as usize);
        let mut surfels = Vec::new();
        for y in 0..self.volume_size[1] {
            for x in 0..self.volume_size[0] {
                samples.clear();
                for sample in 0..NUM_SURFEL_SAMPLES {
                    self.trace_column(context, [x, y], sample, &mut samples);
                }
                samples.sort_unstable_by(FSurfelSample::compare);
                context.convert_column([x, y], &samples, &mut surfels);
            }
        }
        surfels
    }

    /// Clip the half-voxel depth dilation to the capture bounds.
    fn serialize(
        &self,
        index: usize,
        cluster: &FSurfelCluster,
        bounds: [Vector; 2],
    ) -> FLumenCardBuildData {
        let [low, high] = self.local_bounds(bounds);
        let margin = [0., 0., 10.];
        let min: Vector = from_fn(|i| {
            ((cluster.min[i] as f32 - [0., 0., 0.5][i]) * self.voxel_size).max(low[i] - margin[i])
        });
        let max: Vector = from_fn(|i| {
            ((cluster.max[i] as f32 + [1., 1., 1.5][i]) * self.voxel_size).min(high[i] + margin[i])
        });
        let center = from_fn(|i| (max[i] + min[i]) * 0.5);
        let axis = |n: usize| from_fn(|i| f32::from(self.axes[n] == i));
        FLumenCardBuildData {
            axis_aligned_direction_index: index as u8,
            obb: FLumenCardOBBf {
                origin: self.position(center),
                extent: from_fn(|i| (max[i] - min[i]) * 0.5),
                axis_x: axis(0),
                axis_y: axis(1),
                axis_z: self.direction.map(|v| -v),
            },
        }
    }
}

struct FSurfelSample {
    cell_z: i32,
    min_ray_z: i32,
    position: Vector,
    normal: Vector,
}

impl FSurfelSample {
    /// Resolve projection ties in depth, reverse visibility limit and XYZ order.
    fn compare(&self, other: &Self) -> std::cmp::Ordering {
        self.cell_z
            .cmp(&other.cell_z)
            .then_with(|| other.min_ray_z.cmp(&self.min_ray_z))
            .then_with(|| {
                self.position
                    .partial_cmp(&other.position)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    /// Rotate a visibility sample using the Frisvad tangent frame.
    fn direction(&self, [u, v, w]: Vector) -> Vector {
        let [x, y, z] = self.normal;
        let (tx, ty) = if z < -0.9999999 {
            ([0., -1., 0.], [-1., 0., 0.])
        } else {
            let a = 1. / (1. + z);
            let b = -x * y * a;
            ([1. - x * x * a, b, -x], [b, 1. - y * y * a, -y])
        };
        from_fn(|i| tx[i] * u + ty[i] * v + self.normal[i] * w)
    }
}

struct FSurfel {
    coord: [i32; 3],
    min_ray_z: i32,
    coverage: f32,
    weighted_coverage: f32,
}

struct FGenerateCardMeshContext<'a> {
    scene: FEmbreeScene<'a>,
    params: FClusteringParams,
    directions: Vec<Vector>,
}

impl FGenerateCardMeshContext<'_> {
    /// Cycle through the span's positions and reject samples enclosed by back faces.
    fn visibility(&self, span: &[FSurfelSample]) -> Option<f32> {
        let mut hits = 0;
        let mut back_faces = 0;
        for (i, &local) in self.directions.iter().enumerate() {
            let sample = &span[i % span.len()];
            let direction = sample.direction(local);
            if let Some(hit) = self
                .scene
                .trace(sample.position, direction, 0.1, usize::MAX)
            {
                hits += 1;
                if !hit.two_sided
                    && (0..3)
                        .map(|k| f64::from(direction[k]) * f64::from(hit.normal[k]))
                        .sum::<f64>()
                        > 0.
                {
                    back_faces += 1;
                }
            }
        }
        let count = self.directions.len() as f32;
        if hits as f32 > 0.8 * count && back_faces as f32 > 0.2 * count {
            return None;
        }
        Some((count - hits as f32) / count)
    }

    /// Group the sorted depth cells while preserving the column-relative span test.
    fn convert_column(&self, [x, y]: [i32; 2], samples: &[FSurfelSample], out: &mut Vec<FSurfel>) {
        let mut offset = 0;
        for cell in samples.chunk_by(|a, b| a.cell_z == b.cell_z) {
            let mut begin = 0;
            while begin + 1 < cell.len() {
                let limit = cell[begin].min_ray_z;
                let mut end = begin + 1;
                while end < cell.len() && cell[end].min_ray_z == limit {
                    end += 1;
                }
                let span = &samples[offset + begin..offset + end];
                if let Some(visibility) = self.visibility(span) {
                    let coverage = span.len() as f32 / NUM_SURFEL_SAMPLES as f32;
                    out.push(FSurfel {
                        coord: [x, y, span[0].cell_z],
                        min_ray_z: span[0].min_ray_z,
                        coverage,
                        weighted_coverage: coverage * (visibility + 1.),
                    });
                }
                begin = end;
            }
            offset += cell.len();
        }
    }
}

struct FSurfelCluster {
    min: [i32; 3],
    max: [i32; 3],
    coverage: f32,
    weighted_coverage: f32,
    indices: Vec<usize>,
}

impl FSurfelCluster {
    /// Gather unclaimed surfels visible from the chosen near plane.
    fn build(plane: i32, surfels: &[FSurfel], assigned: &[bool]) -> Self {
        let mut cluster = Self {
            min: [i32::MAX; 3],
            max: [i32::MIN; 3],
            coverage: 0.,
            weighted_coverage: 0.,
            indices: Vec::new(),
        };
        for (index, s) in surfels.iter().enumerate() {
            if assigned[index] || s.coord[2] < plane || s.min_ray_z > plane {
                continue;
            }
            for axis in 0..3 {
                cluster.min[axis] = cluster.min[axis].min(s.coord[axis]);
                cluster.max[axis] = cluster.max[axis].max(s.coord[axis]);
            }
            cluster.indices.push(index);
            cluster.coverage += s.coverage;
            cluster.weighted_coverage += s.weighted_coverage;
        }
        cluster
    }

    /// Apply both weighted coverage and unweighted face density thresholds.
    fn valid(&self, minimum: f32, density: f32) -> bool {
        if self.weighted_coverage < minimum || self.indices.is_empty() {
            return false;
        }
        let width = self.max[0] + 1 - self.min[0];
        let height = self.max[1] + 1 - self.min[1];
        self.coverage / (width * height) as f32 > density
    }

    /// Claim the chosen surfels only after comparing every candidate plane.
    fn commit(mut self, assigned: &mut [bool], clusters: &mut Vec<Self>) {
        for index in std::mem::take(&mut self.indices) {
            assigned[index] = true;
        }
        clusters.push(self);
    }

    /// Break equal coverage ties by ascending projected box center.
    fn center(&self) -> [i32; 3] {
        from_fn(|i| self.min[i] + self.max[i])
    }

    /// Fit an exterior projection followed by greedy interior layers.
    fn fit(
        surfels: &[FSurfel],
        depth: i32,
        outer_min: f32,
        density: f32,
        mostly_two_sided: bool,
    ) -> Vec<Self> {
        let mut assigned = vec![false; surfels.len()];
        let mut clusters = Vec::new();
        let exterior = Self::build(0, surfels, &assigned);
        if exterior.valid(outer_min, density) {
            exterior.commit(&mut assigned, &mut clusters);
        }
        if !mostly_two_sided {
            loop {
                let mut best = None;
                let mut weight = 0.;
                for plane in 1..depth {
                    let candidate = Self::build(plane, surfels, &assigned);
                    if candidate.weighted_coverage > weight
                        && candidate.valid(MIN_CLUSTER_COVERAGE, density)
                    {
                        weight = candidate.weighted_coverage;
                        best = Some(candidate);
                    }
                }
                let Some(cluster) = best else { break };
                cluster.commit(&mut assigned, &mut clusters);
            }
        }
        clusters.sort_by(|a, b| {
            b.weighted_coverage
                .total_cmp(&a.weighted_coverage)
                .then_with(|| a.center().cmp(&b.center()))
        });
        clusters
    }
}

struct FSurfelScene {
    bases: [FAxisAlignedDirectionBasis; 6],
    directions: [Vec<FSurfel>; 6],
    outer_min: f32,
}

impl FSurfelScene {
    /// Rebuild all projections at half resolution when the surfel budget overflows.
    fn generate(context: &FGenerateCardMeshContext<'_>, center: Vector, extent: Vector) -> Self {
        let size = extent.map(|v| 2. * v);
        let largest = size.into_iter().fold(0., f32::max);
        let mut limit = 64;
        loop {
            let resolution = (largest / 10. + 0.5).clamp(1., limit as f32);
            let voxel_size = (largest / resolution).max(10.);
            let dims = size.map(|s| ((s / voxel_size).round() as i32).clamp(1, limit));
            let bases =
                from_fn(|index| FAxisAlignedDirectionBasis::new(index, dims, center, voxel_size));
            let directions = bases.map(|basis| basis.generate_surfels(context));
            let count = directions.iter().map(Vec::len).sum::<usize>();
            limit /= 2;
            if count <= 10000 || limit <= 1 {
                let [x, y, z] = dims;
                let average = 2. * (x * y + x * z + y * z) as f32 / 6.;
                return Self {
                    bases,
                    directions,
                    outer_min: MIN_CLUSTER_COVERAGE.min(0.5 * average),
                };
            }
        }
    }

    /// Trim the weakest tail across all six sorted direction lists.
    fn trim(clusters: &mut [Vec<FSurfelCluster>; 6], budget: usize) {
        let count = clusters.iter().map(Vec::len).sum::<usize>();
        for _ in budget..count {
            let mut lowest = f32::MAX;
            let mut index = 0;
            for (axis, list) in clusters.iter().enumerate() {
                if let Some(last) = list.last()
                    && last.weighted_coverage < lowest
                {
                    lowest = last.weighted_coverage;
                    index = axis;
                }
            }
            clusters[index].pop();
        }
    }

    /// Serialize retained projections in axis order and descending coverage.
    fn cards(
        &self,
        bounds: [Vector; 2],
        context: &FGenerateCardMeshContext<'_>,
    ) -> Vec<FLumenCardBuildData> {
        let mut clusters = from_fn(|i| {
            FSurfelCluster::fit(
                &self.directions[i],
                self.bases[i].volume_size[2],
                self.outer_min,
                context.params.min_density / 3.,
                context.scene.mostly_two_sided,
            )
        });
        Self::trim(&mut clusters, context.params.max_lumen_mesh_cards);
        let mut cards = Vec::new();
        for (i, direction) in clusters.iter().enumerate() {
            cards.extend(
                direction
                    .iter()
                    .map(|cluster| self.bases[i].serialize(i, cluster, bounds)),
            );
        }
        cards
    }
}

impl FClusteringParams {
    /// Generate the static mesh's local card representation from triangle material flags.
    pub fn build_mesh_cards(
        self,
        faces: &[Face],
        two_sided: &[bool],
    ) -> Result<FCardRepresentationData, String> {
        self.build_with_distance_field(faces, two_sided, None)
            .map_err(|e| format!("Build source mesh cards: {e}"))
    }

    /// Prefer the derived distance field bounds when the source model generates a volume.
    pub fn build_with_distance_field(
        self,
        faces: &[Face],
        two_sided: &[bool],
        field: Option<FDistanceFieldBuildSettings>,
    ) -> Result<FCardRepresentationData, String> {
        if faces.is_empty() || (!two_sided.is_empty() && two_sided.len() != faces.len()) {
            return Err(format!(
                "Invalid mesh card source with {} triangles and {} flags",
                faces.len(),
                two_sided.len()
            ));
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for point in faces.iter().flatten() {
            for i in 0..3 {
                if !point[i].is_finite() {
                    return Err("Non-finite mesh card source vertex".into());
                }
                min[i] = min[i].min(point[i]);
                max[i] = max[i].max(point[i]);
            }
        }
        self.build_with_render_bounds(faces, two_sided, field, [min, max])
            .map_err(|e| format!("Build cards from face extents: {e}"))
    }

    /// Keep mesh bounds shared by distance fields and cards even when the LOD geometry differs.
    pub fn build_with_render_bounds(
        self,
        faces: &[Face],
        two_sided: &[bool],
        field: Option<FDistanceFieldBuildSettings>,
        bounds: [Vector; 2],
    ) -> Result<FCardRepresentationData, String> {
        self.build_with_sections(faces, two_sided, &[], field, bounds)
            .map_err(|e| format!("Build unfiltered mesh cards: {e}"))
    }

    /// Apply section visibility without changing primitive identities or sidedness counts.
    pub fn build_with_sections(
        self,
        faces: &[Face],
        two_sided: &[bool],
        included: &[bool],
        field: Option<FDistanceFieldBuildSettings>,
        [mut min, mut max]: [Vector; 2],
    ) -> Result<FCardRepresentationData, String> {
        if !included.is_empty() && included.len() != faces.len() {
            return Err(format!(
                "Expected {} section flags, got {}",
                faces.len(),
                included.len()
            ));
        }
        if faces.is_empty() || (!two_sided.is_empty() && two_sided.len() != faces.len()) {
            return Err(format!(
                "Invalid card mesh with {} faces and {} flags",
                faces.len(),
                two_sided.len()
            ));
        }
        if (0..3).any(|i| !min[i].is_finite() || !max[i].is_finite() || min[i] > max[i])
            || faces.iter().flatten().flatten().any(|v| !v.is_finite())
        {
            return Err("Invalid card geometry or render bounds".into());
        }
        let mut scene = FEmbreeScene::new(faces, two_sided);
        let has_geometry = scene.retain_distance_field_triangles(included);
        if let Some(settings) = field
            && let Some(volume) = settings
                .build_bounds([min, max], scene.mostly_two_sided)
                .map_err(|e| format!("Derive mesh card volume: {e}"))?
        {
            [min, max] = volume.local_space_mesh_bounds;
        }
        let center: Vector = from_fn(|i| (max[i] + min[i]) * 0.5);
        let extent: Vector = from_fn(|i| ((max[i] - min[i]) * 0.5 + 1.).max(1.));
        let bounds = [
            from_fn(|i| center[i] - extent[i]),
            from_fn(|i| center[i] + extent[i]),
        ];
        if bounds.iter().flatten().any(|v| !v.is_finite()) {
            return Err("Expanded mesh card bounds overflow".into());
        }
        let mut seed = 0u32;
        let directions =
            mesh_representation_common::generate_stratified_uniform_hemisphere_samples(32, || {
                seed = seed.wrapping_mul(196314165).wrapping_add(907633515);
                f32::from_bits(0x3f800000 | (seed >> 9)) - 1.
            });
        let context = FGenerateCardMeshContext {
            scene,
            params: self,
            directions,
        };
        let card_build_data = if self.max_lumen_mesh_cards == 0 || !has_geometry {
            Vec::new()
        } else {
            FSurfelScene::generate(&context, center, extent).cards([min, max], &context)
        };
        Ok(FCardRepresentationData {
            mesh_cards_build_data: FMeshCardsBuildData {
                bounds,
                mostly_two_sided: context.scene.mostly_two_sided,
                card_build_data,
            },
        })
    }
}

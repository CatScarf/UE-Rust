use crate::dynamic_mesh3::FDynamicMesh3;
use crate::math_util::FMathd;
use crate::spatial_point_set_hash_table::FPointSetHashtable;

/// Distribution mode for sample radii matching UE 6 FMeshSurfacePointSampling::ESizeDistribution.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ESizeDistribution {
    #[default]
    Uniform,
    Smaller,
    Larger,
}

/// Interpretation mode for per-sample weights matching UE 6 FMeshSurfacePointSampling::EInterpretWeightMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EInterpretWeightMode {
    #[default]
    WeightedRandom,
    RadiusInterp,
    RadiusInterpInverted,
}

/// Single Poisson-disk surface sample frame `(position, normal, triangle_id, barycentric, radius)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FMeshSurfaceSample {
    pub position: [f64; 3],
    pub normal: [f64; 3],
    pub triangle_id: i32,
    pub bary_coords: [f64; 3],
    pub radius: f64,
}

/// Poisson-disk surface point sampler on FDynamicMesh3 matching UE 6 FMeshSurfacePointSampling.
#[derive(Debug, Clone)]
pub struct FMeshSurfacePointSampling {
    pub sample_radius: f64,
    pub max_samples: usize,
    pub random_seed: u64,
    pub sub_sample_density: f64,
    pub size_distribution: ESizeDistribution,
    pub interpret_weight_mode: EInterpretWeightMode,
    pub samples: Vec<FMeshSurfaceSample>,
}

impl Default for FMeshSurfacePointSampling {
    /// Construct sampler with UE 6 default radius `1.0` and `sub_sample_density = 10.0`.
    fn default() -> Self {
        Self {
            sample_radius: 1.0,
            max_samples: 10_000,
            random_seed: 31337,
            sub_sample_density: 10.0,
            size_distribution: ESizeDistribution::Uniform,
            interpret_weight_mode: EInterpretWeightMode::WeightedRandom,
            samples: Vec::new(),
        }
    }
}

impl FMeshSurfacePointSampling {
    /// Generate Poisson-disk surface samples across all live triangles of `mesh`.
    pub fn compute_poisson(&mut self, mesh: &FDynamicMesh3) {
        self.samples.clear();
        if mesh.triangle_count == 0 || self.sample_radius <= 0.0 || self.max_samples == 0 {
            return;
        }
        let mut tri_ids = Vec::new();
        let mut cdf = Vec::new();
        let mut total_area = 0.0;
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) {
                continue;
            }
            let tri = mesh.get_triangle(tid);
            let area = FMathd::triangle_area(
                mesh.get_vertex(tri.a),
                mesh.get_vertex(tri.b),
                mesh.get_vertex(tri.c),
            );
            if area.is_finite() && area > 0.0 {
                total_area += area;
                tri_ids.push(tid);
                cdf.push(total_area);
            }
        }
        if total_area <= 0.0 {
            return;
        }
        let disk_area = std::f64::consts::PI * self.sample_radius * self.sample_radius;
        let est_samples = ((total_area / disk_area).ceil() as usize).clamp(1, self.max_samples);
        let dense_count = ((est_samples as f64 * self.sub_sample_density).ceil() as usize)
            .clamp(est_samples, self.max_samples.saturating_mul(16));

        let mut rng = self.random_seed ^ 0x9E37_79B9_7F4A_7C15;
        let mut candidates = Vec::with_capacity(dense_count);
        for _ in 0..dense_count {
            let u_area = next_f64(&mut rng) * total_area;
            let idx = cdf.partition_point(|&a| a < u_area).min(tri_ids.len() - 1);
            let tid = tri_ids[idx];
            let tri = mesh.get_triangle(tid);
            let a = mesh.get_vertex(tri.a);
            let b = mesh.get_vertex(tri.b);
            let c = mesh.get_vertex(tri.c);
            let r1 = next_f64(&mut rng).sqrt();
            let r2 = next_f64(&mut rng);
            let bary = [1.0 - r1, r1 * (1.0 - r2), r1 * r2];
            let pos = [
                a[0] * bary[0] + b[0] * bary[1] + c[0] * bary[2],
                a[1] * bary[0] + b[1] * bary[1] + c[1] * bary[2],
                a[2] * bary[0] + b[2] * bary[1] + c[2] * bary[2],
            ];
            let normal = FMathd::triangle_normal(a, b, c);
            candidates.push(FMeshSurfaceSample {
                position: pos,
                normal,
                triangle_id: tid,
                bary_coords: bary,
                radius: self.sample_radius,
            });
        }

        let min_dist = 2.0 * self.sample_radius;
        let min_dist_sq = min_dist * min_dist;
        let mut accepted_pts = Vec::with_capacity(est_samples);
        let mut grid = FPointSetHashtable {
            cell_size: min_dist.max(1.0e-6),
            ..FPointSetHashtable::default()
        };

        for cand in candidates {
            if self.samples.len() >= self.max_samples {
                break;
            }
            let cell = grid.to_grid(cand.position);
            let mut conflict = false;
            'check: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(bucket) =
                            grid.grid.get(&[cell[0] + dx, cell[1] + dy, cell[2] + dz])
                        {
                            for &existing_idx in bucket {
                                let d = FMathd::sub3(
                                    cand.position,
                                    accepted_pts[existing_idx as usize],
                                );
                                if FMathd::dot3(d, d) < min_dist_sq {
                                    conflict = true;
                                    break 'check;
                                }
                            }
                        }
                    }
                }
            }
            if !conflict {
                let idx = accepted_pts.len() as i32;
                accepted_pts.push(cand.position);
                grid.grid.entry(cell).or_default().push(idx);
                self.samples.push(cand);
            }
        }
    }
}

/// Deterministic splitmix64 PRNG returning a uniform float in `[0, 1)`.
fn next_f64(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
}

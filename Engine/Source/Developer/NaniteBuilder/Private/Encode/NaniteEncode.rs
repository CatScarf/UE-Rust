/// A common power-of-two grid keeps shared vertices coincident across cluster boundaries.
pub struct FPositionGrid {
    precision: i32,
    scale: f32,
}

struct FClusterBounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl FClusterBounds {
    /// Gather only positions referenced by the cluster.
    fn from_indices(vertices: &[[f32; 3]], faces: &[[usize; 3]]) -> Result<Self, String> {
        let mut bounds = Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        };
        for &index in faces.as_flattened() {
            let position = vertices
                .get(index)
                .ok_or_else(|| format!("Missing Nanite vertex {index} of {}", vertices.len()))?;
            for (axis, &value) in position.iter().enumerate() {
                if !value.is_finite() {
                    return Err(format!(
                        "Non-finite Nanite coordinate at vertex {index} axis {axis}"
                    ));
                }
                bounds.min[axis] = bounds.min[axis].min(value);
                bounds.max[axis] = bounds.max[axis].max(value);
            }
        }
        Ok(bounds)
    }

    /// Measure the half diagonal for the leaf density heuristic.
    fn radius(&self) -> f32 {
        self.max
            .iter()
            .zip(self.min)
            .map(|(hi, lo)| {
                let extent = (hi - lo) * 0.5;
                extent * extent
            })
            .sum::<f32>()
            .sqrt()
    }

    /// Check the signed grid origin and the unsigned per-axis position deltas.
    fn fits(&self, scale: f32) -> bool {
        self.min.iter().zip(self.max).all(|(&lo, hi)| {
            let min = FPositionGrid::round(lo, scale);
            let max = FPositionGrid::round(hi, scale);
            min >= i32::MIN as f32
                && max < i32::MAX as f32
                && max as i64 - (min as i64) < (1_i64 << 21)
        })
    }
}

impl FPositionGrid {
    pub const MAX_TRIANGLES: usize = 128;

    /// Match platform RoundToFloat, including negative half steps.
    fn round(value: f32, scale: f32) -> f32 {
        (value * scale + 0.5).floor()
    }

    /// Select a shared precision from the geometric mean of nonempty leaf extents.
    pub fn from_leaves<'a>(
        vertices: &[[f32; 3]],
        leaves: impl IntoIterator<Item = &'a [[usize; 3]]>,
        requested: i32,
    ) -> Result<Self, String> {
        let mut bounds = Vec::new();
        let mut weight = 0;
        let mut total = 0.;
        for (index, faces) in leaves.into_iter().enumerate() {
            if faces.is_empty() {
                continue;
            }
            if faces.len() > Self::MAX_TRIANGLES {
                return Err(format!("Nanite leaf {index} exceeds the triangle limit"));
            }
            let leaf = FClusterBounds::from_indices(vertices, faces)
                .map_err(|e| format!("Measure Nanite leaf {index}: {e}"))?;
            let size = leaf.radius();
            if size > 0. && requested == i32::MIN {
                total += f64::from(size.log2());
                weight += 1;
            }
            bounds.push(leaf);
        }
        if bounds.is_empty() {
            return Err("No Nanite leaf geometry to quantize".into());
        }
        let mut precision = if requested == i32::MIN {
            let mean = total / f64::from(weight.max(1));
            (7 - (mean + 0.5).floor() as i32).max(4)
        } else {
            requested
        }
        .clamp(-20, 43);
        let mut scale = 2_f32.powi(precision);
        for leaf in bounds {
            while !leaf.fits(scale) {
                if precision == -20 {
                    return Err("Nanite position range exceeds the 21-bit cluster encoding".into());
                }
                precision -= 1;
                scale *= 0.5;
            }
        }
        Ok(Self { precision, scale })
    }

    /// Report the precision shared by all cluster position streams.
    pub fn precision(&self) -> i32 {
        self.precision
    }

    /// Reconstruct grid positions in local space before any instance transforms.
    pub fn apply(&self, vertices: &mut [[f32; 3]]) {
        let step = self.scale.recip();
        use rayon::prelude::*;
        let project = |value: &mut f32| *value = Self::round(*value, self.scale) * step;
        let values = vertices.as_flattened_mut();
        if values.len() >= 65536 {
            values.par_iter_mut().with_min_len(16384).for_each(project);
        } else {
            values.iter_mut().for_each(project);
        }
    }
}

use super::{FBlendSample, FBlendSampleData, UBlendSpace};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Debug)]
pub struct FBlendParameter {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub divisions: usize,
    pub wrap: bool,
}

impl FBlendParameter {
    /// Decode one editor axis with the native defaults for omitted properties.
    pub(super) fn read(tag: &FPropertyTag<'_>, pkg: &FPackage) -> Result<Self, String> {
        let fields =
            FPropertyTag::fields(&mut FArchive::new(tag.data), &pkg.names, pkg.summary.ue5)
                .map_err(|e| format!("Parameter fields: {e}"))?;
        let mut parameter = Self {
            name: String::new(),
            min: 0.,
            max: 100.,
            divisions: 4,
            wrap: false,
        };
        for field in fields {
            let mut ar = FArchive::new(field.data);
            match field.name.as_str() {
                "DisplayName" => {
                    parameter.name = ar.string().map_err(|e| format!("Axis label: {e}"))?
                }
                "Min" => {
                    parameter.min = scalar(&field).map_err(|e| format!("Axis minimum: {e}"))?
                }
                "Max" => {
                    parameter.max = scalar(&field).map_err(|e| format!("Axis maximum: {e}"))?
                }
                "GridNum" => {
                    parameter.divisions = ar
                        .count("grid divisions")
                        .map_err(|e| format!("Axis grid: {e}"))?
                }
                "bWrapInput" => parameter.wrap = field.flags & 16 != 0,
                _ => {}
            }
        }
        if parameter.min >= parameter.max || parameter.divisions == 0 {
            return Err(format!("Invalid blend axis {}", parameter.name));
        }
        Ok(parameter)
    }

    /// Map a parameter to the normalized space used by the exported triangles.
    pub fn normalize(&self, value: f64) -> f64 {
        let fraction = (value - self.min) / (self.max - self.min);
        if self.wrap && !(0.0..=1.).contains(&fraction) {
            fraction.rem_euclid(1.)
        } else {
            fraction.clamp(0., 1.)
        }
    }

    /// Convert a viewport coordinate to the displayed animation parameter.
    pub fn value(&self, fraction: f64) -> f64 {
        self.min + (self.max - self.min) * fraction.clamp(0., 1.)
    }
}

/// Read a finite single-precision property without assuming aligned storage.
pub(super) fn scalar(tag: &FPropertyTag<'_>) -> Result<f64, String> {
    let v = f32::from_le_bytes(
        tag.data
            .try_into()
            .map_err(|e| format!("{} scalar: {e}", tag.name))?,
    );
    if !v.is_finite() {
        return Err(format!("Nonfinite {}", tag.name));
    }
    Ok(f64::from(v))
}

pub struct FBlendSpaceTriangle {
    pub indices: [usize; 3],
    pub vertices: [[f64; 2]; 3],
    determinant: f64,
}

/// Subtract two normalized coordinates.
fn subtract(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// Return twice the signed area of the parallelogram's generating triangle.
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

impl FBlendSpaceTriangle {
    /// Read authored topology and normalized coordinates rather than retriangulating the grid.
    pub(super) fn read(tags: &[FPropertyTag<'_>], count: usize) -> Result<Self, String> {
        let mut indices = [0; 3];
        let mut vertices = [[0.; 2]; 3];
        for field in tags {
            let mut ar = FArchive::new(field.data);
            match field.name.as_str() {
                "SampleIndices" => {
                    *indices.get_mut(field.index).ok_or("Bad sample corner")? =
                        ar.count("sample")
                            .map_err(|e| format!("Triangle sample: {e}"))?
                }
                "Vertices" => {
                    *vertices.get_mut(field.index).ok_or("Bad vertex corner")? = ar
                        .doubles()
                        .map_err(|e| format!("Triangle coordinate: {e}"))?
                }
                _ => {}
            }
        }
        let [a, b, c] = vertices;
        let determinant = cross(subtract(b, a), subtract(c, a));
        if !determinant.is_finite()
            || determinant.abs() <= f64::EPSILON
            || indices.iter().any(|&i| i >= count)
        {
            return Err(format!("Invalid blend triangle {indices:?}"));
        }
        Ok(Self {
            indices,
            vertices,
            determinant,
        })
    }

    /// Find barycentric contributions for a point on or inside the triangle.
    fn weights(&self, p: [f64; 2]) -> Option<[f64; 3]> {
        let [a, b, c] = self.vertices;
        let v = cross(subtract(p, a), subtract(c, a)) / self.determinant;
        let w = cross(subtract(b, a), subtract(p, a)) / self.determinant;
        let weights = [1. - v - w, v, w];
        weights.iter().all(|&x| x >= -1e-9).then_some(weights)
    }

    /// Project an out-of-hull coordinate onto the closest point of a triangle edge.
    fn nearest(&self, p: [f64; 2]) -> (f64, [f64; 3]) {
        let mut best = (f64::INFINITY, [0.; 3]);
        for i in 0..3 {
            let j = (i + 1) % 3;
            let [x, y] = subtract(p, self.vertices[i]);
            let [u, v] = subtract(self.vertices[j], self.vertices[i]);
            let t = ((x * u + y * v) / (u * u + v * v)).clamp(0., 1.);
            let distance = (x - u * t).powi(2) + (y - v * t).powi(2);
            if distance < best.0 {
                best = (distance, [0.; 3]);
                best.1[i] = 1. - t;
                best.1[j] = t;
            }
        }
        best
    }
}

impl UBlendSpace {
    /// Reuse the last triangle before searching the other cells and the convex hull.
    fn locate(&self, p: [f64; 2], cached: usize) -> Result<(usize, [f64; 3]), String> {
        if let Some(t) = self.triangles.get(cached)
            && let Some(w) = t.weights(p)
        {
            return Ok((cached, w));
        }
        for (i, triangle) in self.triangles.iter().enumerate() {
            if let Some(w) = triangle.weights(p) {
                return Ok((i, w));
            }
        }
        self.triangles
            .iter()
            .enumerate()
            .map(|(i, t)| (i, t.nearest(p)))
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
            .map(|(i, (_, w))| (i, w))
            .ok_or_else(|| "No triangle for blend input".into())
    }

    /// Resolve up to three clips and merge duplicate animation references at shared vertices.
    pub fn samples_from_blend_input(
        &self,
        input: [f64; 2],
        cached: &mut usize,
        output: &mut Vec<FBlendSampleData>,
    ) -> Result<(), String> {
        if !input.iter().all(|v| v.is_finite()) {
            return Err("Nonfinite blend input".into());
        }
        let p = std::array::from_fn(|i| self.axes[i].normalize(input[i]));
        output.clear();
        let mut add = |slot: usize, weight: f64| {
            if weight <= 1e-5 {
                return;
            }
            let FBlendSample { clip, rate, .. } = self.samples[slot];
            if let Some(entry) = output.iter_mut().find(|v| v.clip == clip) {
                entry.rate = (entry.rate * entry.weight + rate * weight) / (entry.weight + weight);
                entry.weight += weight;
            } else {
                output.push(FBlendSampleData { clip, weight, rate })
            }
        };
        if let Some(line) = &self.line {
            line.sample(p, cached, add);
        } else {
            let (index, weights) = self
                .locate(p, *cached)
                .map_err(|e| format!("Find blend cell: {e}"))?;
            *cached = index;
            for (slot, weight) in self.triangles[index].indices.into_iter().zip(weights) {
                add(slot, weight)
            }
        }
        let total = output.iter().map(|v| v.weight).sum::<f64>();
        if total <= 0. {
            return Err("Blend has no active samples".into());
        }
        for sample in &mut *output {
            sample.weight /= total
        }
        output.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        Ok(())
    }
}

use super::data::scalar;
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

struct FBlendSpaceSegment {
    indices: [usize; 2],
    vertices: [f64; 2],
}

impl FBlendSpaceSegment {
    /// Read the two endpoints of a normalized interval along the active parameter.
    fn read(row: &[FPropertyTag<'_>], count: usize) -> Result<Self, String> {
        let mut indices = [0; 2];
        let mut vertices = [0.; 2];
        for field in row {
            match field.name.as_str() {
                "SampleIndices" => {
                    *indices
                        .get_mut(field.index)
                        .ok_or("Invalid segment index")? = FArchive::new(field.data)
                        .count("sample index")
                        .map_err(|e| format!("Segment sample: {e}"))?
                }
                "Vertices" => {
                    *vertices
                        .get_mut(field.index)
                        .ok_or("Invalid segment coordinate")? =
                        scalar(field).map_err(|e| format!("Segment vertex: {e}"))?
                }
                _ => {}
            }
        }
        if indices.iter().any(|&i| i >= count) || vertices[0] >= vertices[1] {
            return Err(format!("Invalid segment {indices:?} at {vertices:?}"));
        }
        Ok(Self { indices, vertices })
    }
}

#[derive(Default)]
struct FEditorElement {
    indices: [Option<usize>; 3],
    weights: [f64; 3],
}

impl FEditorElement {
    /// Preserve sparse sample weights at an editor grid node.
    fn read(row: &[FPropertyTag<'_>], count: usize) -> Result<Self, String> {
        let mut result = Self::default();
        for field in row {
            match field.name.as_str() {
                "Indices" => {
                    let id = FArchive::new(field.data)
                        .i32("grid sample")
                        .map_err(|e| format!("Grid node: {e}"))?;
                    *result
                        .indices
                        .get_mut(field.index)
                        .ok_or("Invalid grid corner")? =
                        usize::try_from(id).ok().filter(|&i| i < count);
                }
                "Weights" => {
                    *result
                        .weights
                        .get_mut(field.index)
                        .ok_or("Invalid grid weight slot")? =
                        scalar(field).map_err(|e| format!("Grid weight: {e}"))?
                }
                _ => {}
            }
        }
        if !result
            .indices
            .iter()
            .zip(result.weights)
            .any(|(i, w)| i.is_some() && w > 0.)
        {
            return Err("Grid node has no assigned samples".into());
        }
        Ok(result)
    }
}

pub struct FBlendSpace1D {
    pub axis: usize,
    segments: Vec<FBlendSpaceSegment>,
    grid: Vec<FEditorElement>,
}

impl FBlendSpace1D {
    /// Load the active dimension from the asset, including vertical-only aim offsets.
    pub(super) fn dimension(fields: &[FPropertyTag<'_>]) -> Result<Option<usize>, String> {
        let Some(field) = fields.iter().find(|f| f.name == "DimensionIndices") else {
            return Ok(None);
        };
        let mut ar = FArchive::new(field.data);
        let count = ar
            .count("dimensions")
            .map_err(|e| format!("Blend dimensions: {e}"))?;
        if count != 1 {
            return Ok(None);
        }
        let axis = ar
            .count("axis index")
            .map_err(|e| format!("Active axis: {e}"))?;
        if axis >= 2 {
            return Err(format!("Unsupported blend dimension {axis}"));
        }
        Ok(Some(axis))
    }

    /// Resolve the serialized interpolation mode without resampling the source data.
    pub(super) fn read(
        fields: &[FPropertyTag<'_>],
        pkg: &FPackage,
        axis: usize,
        count: usize,
        divisions: usize,
    ) -> Result<Self, String> {
        let mut result = Self {
            axis,
            segments: Vec::new(),
            grid: Vec::new(),
        };
        if fields
            .iter()
            .any(|f| f.name == "bInterpolateUsingGrid" && f.flags & 16 != 0)
        {
            let tag = fields
                .iter()
                .find(|f| f.name == "GridSamples")
                .ok_or("Missing grid data")?;
            let rows = tag
                .structures(&pkg.names, pkg.summary.ue5, "EditorElement")
                .map_err(|e| format!("Editor grid: {e}"))?;
            if rows.len() != divisions + 1 {
                return Err(format!(
                    "Expected {} nodes, found {}",
                    divisions + 1,
                    rows.len()
                ));
            }
            for (i, row) in rows.iter().enumerate() {
                result.grid.push(
                    FEditorElement::read(row, count)
                        .map_err(|e| format!("Grid sample {i}: {e}"))?,
                );
            }
        } else {
            let tag = fields
                .iter()
                .find(|f| f.name == "BlendSpaceData")
                .ok_or("Missing interval topology")?;
            let tags =
                FPropertyTag::fields(&mut FArchive::new(tag.data), &pkg.names, pkg.summary.ue5)
                    .map_err(|e| format!("Interval data: {e}"))?;
            let rows = tags
                .iter()
                .find(|f| f.name == "Segments")
                .ok_or("Missing blend segments")?
                .structures(&pkg.names, pkg.summary.ue5, "BlendSpaceSegment")
                .map_err(|e| format!("Segments: {e}"))?;
            for (i, row) in rows.iter().enumerate() {
                result.segments.push(
                    FBlendSpaceSegment::read(row, count)
                        .map_err(|e| format!("Segment {i}: {e}"))?,
                );
            }
            if result.segments.is_empty() {
                return Err("No blend segments".into());
            }
            result
                .segments
                .sort_by(|a, b| a.vertices[0].total_cmp(&b.vertices[0]));
        }
        Ok(result)
    }

    /// Visit nonzero corner contributions from the two neighboring nodes.
    pub(super) fn sample(&self, p: [f64; 2], cached: &mut usize, mut add: impl FnMut(usize, f64)) {
        let value = p[self.axis];
        if !self.grid.is_empty() {
            let coordinate = value * (self.grid.len() - 1) as f64;
            *cached = (coordinate.floor() as usize).min(self.grid.len() - 2);
            let t = coordinate - *cached as f64;
            for (node, factor) in self.grid[*cached..=*cached + 1].iter().zip([1. - t, t]) {
                for (slot, weight) in node.indices.iter().zip(node.weights) {
                    if let Some(index) = slot {
                        add(*index, weight * factor)
                    }
                }
            }
        } else {
            *cached = self
                .segments
                .partition_point(|s| s.vertices[1] < value)
                .min(self.segments.len() - 1);
            let segment = &self.segments[*cached];
            let [a, b] = segment.vertices;
            let t = ((value - a) / (b - a)).clamp(0., 1.);
            add(segment.indices[0], 1. - t);
            add(segment.indices[1], t);
        }
    }
}

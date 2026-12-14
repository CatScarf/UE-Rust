use crate::FNiagaraRendererSprites;
use rhi::{FRHIMeshBatch, FRHIMeshSection, FSimpleElementVertex};
use std::{collections::BTreeMap, path::Path};
use ue_engine::FSceneView;

#[derive(Clone, Copy)]
pub struct FRibbonPoint {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub width: f32,
    pub time: f32,
}

pub type FRibbonBatches = BTreeMap<String, Vec<Vec<FRibbonPoint>>>;

/// Compute a view-facing cross section perpendicular to the local trail direction.
fn side(points: &[FRibbonPoint], i: usize, center: [f32; 3], view: &FSceneView) -> [f32; 3] {
    let a = points[i.saturating_sub(1)].position;
    let b = points[(i + 1).min(points.len() - 1)].position;
    let axis: [f32; 3] = std::array::from_fn(|j| {
        let x = (j + 1) % 3;
        let y = (j + 2) % 3;
        (b[x] - a[x]) * center[y] - (b[y] - a[y]) * center[x]
    });
    let len = axis.iter().map(|x| x * x).sum::<f32>().sqrt();
    if len <= f32::EPSILON {
        view.right
    } else {
        axis.map(|x| x / len)
    }
}

/// Emit an indexed strip with normalized arc-length UVs and no links between particles.
fn strip(
    points: &[FRibbonPoint],
    view: &FSceneView,
    frame: &mut FRHIMeshBatch,
) -> Result<f32, String> {
    let length = |a: &FRibbonPoint, b: &FRibbonPoint| {
        a.position
            .iter()
            .zip(b.position)
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f32>()
            .sqrt()
    };
    let total = points.windows(2).map(|w| length(&w[0], &w[1])).sum::<f32>();
    if total <= f32::EPSILON {
        return Ok(0.);
    }
    let first = u32::try_from(frame.vertices.len()).map_err(|e| format!("Ribbon base: {e}"))?;
    let count = u32::try_from(points.len()).map_err(|e| format!("Ribbon vertices: {e}"))?;
    if count > (u32::MAX - first) / 2 {
        return Err("Ribbon index overflow".into());
    }
    let mut previous = None::<[f32; 3]>;
    let mut distance = 0.;
    let mut extent = 0_f32;
    for (i, p) in points.iter().enumerate() {
        let center = std::array::from_fn(|j| p.position[j] - view.origin[j]);
        let depth = center
            .iter()
            .zip(view.forward)
            .map(|(x, y)| x * y)
            .sum::<f32>();
        if depth > 0. {
            extent = extent.max(view.focal * total / depth)
        }
        let mut axis = side(points, i, center, view);
        if previous.is_some_and(|a| a.iter().zip(axis).map(|(x, y)| x * y).sum::<f32>() < 0.) {
            axis = axis.map(|x| -x)
        }
        previous = Some(axis);
        if i > 0 {
            distance += length(&points[i - 1], p)
        }
        for t in [0., 1.] {
            let position = std::array::from_fn(|j| center[j] + (t - 0.5) * p.width * axis[j]);
            frame.vertices.push(FSimpleElementVertex {
                position,
                uv: [distance / total, t],
                color: p.color.map(|x| (x.clamp(0., 1.) * 255.).round() as u8),
                id: [0; 4],
            });
        }
        if i > 0 {
            let base = first + (i as u32 - 1) * 2;
            frame.indices.extend([0, 1, 2, 2, 1, 3].map(|j| base + j))
        }
    }
    Ok(extent)
}

impl FNiagaraRendererSprites {
    /// Share material resources across ribbon batches using the same vertex color contract.
    pub fn append_ribbons(
        &mut self,
        content: &Path,
        view: &FSceneView,
        batches: &FRibbonBatches,
        frame: &mut FRHIMeshBatch,
    ) -> Result<(), String> {
        for (material, trails) in batches {
            let start = frame.indices.len();
            let mut extent = 0_f32;
            for trail in trails {
                extent = extent
                    .max(strip(trail, view, frame).map_err(|e| format!("Ribbon {material}: {e}"))?);
            }
            if frame.indices.len() == start {
                continue;
            }
            let (texture, blend) = self
                .resource(content, material, extent)
                .map_err(|e| format!("Ribbon material {material}: {e}"))?;
            frame.sections.push(FRHIMeshSection {
                particle: None,
                first: u32::try_from(start).map_err(|e| format!("Ribbon offset: {e}"))?,
                count: u32::try_from(frame.indices.len() - start)
                    .map_err(|e| format!("Ribbon indices: {e}"))?,
                texture: Some(texture),
                blend,
            });
        }
        Ok(())
    }
}

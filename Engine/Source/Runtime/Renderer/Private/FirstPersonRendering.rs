use rhi::{FRHIMeshSection, FSimpleElementVertex as Vertex};
use std::sync::Arc;
use ue_engine::material_compiler::FFirstPersonMaterial;

pub(super) struct FMask<'a> {
    pub program: &'a FFirstPersonMaterial,
    pub object: [f32; 3],
    pub origin: [f32; 3],
    pub first: bool,
}

impl FMask<'_> {
    /// Test the same camera-relative position passed to the material's world position input.
    fn visible(&self, point: [f32; 3]) -> bool {
        self.program
            .visible(point, self.object, self.origin, self.first)
    }

    /// Bisect a straddling edge and interpolate attributes on its visible boundary.
    fn intersection(&self, inside: Vertex, outside: Vertex) -> Vertex {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let location = |t| std::array::from_fn(|i| mix(inside.position[i], outside.position[i], t));
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..16 {
            let t = (lo + hi) * 0.5;
            if self.visible(location(t)) {
                lo = t
            } else {
                hi = t
            }
        }
        Vertex {
            position: location(lo),
            uv: std::array::from_fn(|i| mix(inside.uv[i], outside.uv[i], lo)),
            color: std::array::from_fn(|i| {
                mix(f32::from(inside.color[i]), f32::from(outside.color[i]), lo).round() as u8
            }),
            id: inside.id,
        }
    }

    /// Triangulate the surviving polygon without changing winding or sharing vertices across seams.
    fn boundary(
        &self,
        triangle: [u32; 3],
        keep: [bool; 3],
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) -> Result<(), String> {
        let mut polygon = [0; 4];
        let mut n = 0;
        for i in 0..3 {
            let j = (i + 1) % 3;
            if keep[i] {
                polygon[n] = triangle[i];
                n += 1
            }
            if keep[i] == keep[j] {
                continue;
            }
            let (a, b) = if keep[i] { (i, j) } else { (j, i) };
            let point = self.intersection(
                vertices[triangle[a] as usize],
                vertices[triangle[b] as usize],
            );
            polygon[n] = u32::try_from(vertices.len())
                .map_err(|e| format!("Mask intersection index: {e}"))?;
            n += 1;
            vertices.push(point);
        }
        indices.extend_from_slice(&polygon[..3]);
        if n == 4 {
            indices.extend_from_slice(&[polygon[0], polygon[2], polygon[3]])
        }
        Ok(())
    }
}

pub(super) struct FMaskedDraw {
    pub indices: Arc<[u32]>,
    pub sections: Arc<[FRHIMeshSection]>,
}

impl FMaskedDraw {
    /// Keep immutable index buffers when no enabled material requests spatial clipping.
    pub fn build(
        original: &Arc<[u32]>,
        sections: &Arc<[FRHIMeshSection]>,
        masks: &[FMask<'_>],
        vertices: &mut Vec<Vertex>,
    ) -> Result<Self, String> {
        if sections.len() != masks.len() {
            return Err("Mismatched spatial material count".into());
        }
        if !masks.iter().any(|m| m.program.masked()) {
            return Ok(Self {
                indices: original.clone(),
                sections: sections.clone(),
            });
        }
        let mut result = Vec::with_capacity(original.len());
        let mut batches = Vec::with_capacity(sections.len());
        let mut visible = vec![None; vertices.len()];
        for (mask, section) in masks.iter().zip(sections.iter()) {
            let first = result.len();
            let start = section.first as usize;
            let source = original
                .get(start..start + section.count as usize)
                .ok_or("Invalid masked section")?;
            if mask.program.masked() {
                visible.fill(None);
                for &tri in source.as_chunks::<3>().0 {
                    let keep = tri.map(|index| {
                        let i = index as usize;
                        *visible[i].get_or_insert_with(|| mask.visible(vertices[i].position))
                    });
                    match keep {
                        [true, true, true] => result.extend_from_slice(&tri),
                        [false, false, false] => {}
                        _ => mask
                            .boundary(tri, keep, vertices, &mut result)
                            .map_err(|e| format!("Cut mesh triangle: {e}"))?,
                    }
                }
            } else {
                result.extend_from_slice(source)
            }
            if first != result.len() {
                batches.push(FRHIMeshSection {
                    first: u32::try_from(first).map_err(|e| format!("Masked start: {e}"))?,
                    count: u32::try_from(result.len() - first)
                        .map_err(|e| format!("Masked count: {e}"))?,
                    texture: section.texture.clone(),
                });
            }
        }
        if result.as_slice() == original.as_ref() {
            return Ok(Self {
                indices: original.clone(),
                sections: sections.clone(),
            });
        }
        Ok(Self {
            indices: result.into(),
            sections: batches.into(),
        })
    }
}

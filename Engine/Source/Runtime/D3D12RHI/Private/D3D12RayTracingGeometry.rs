use std::sync::Weak;

pub(super) struct FGeometryKey {
    revision: Weak<()>,
    primitive: u32,
    stride: usize,
    cast_shadow: bool,
}

impl FGeometryKey {
    /// Compare weak revisions without extending the lifetime of unloaded meshes.
    pub(super) fn matches(&self, geometry: &rhi::FRHIRayTracingGeometry<'_>) -> bool {
        self.primitive == geometry.primitive
            && self.stride == geometry.stride
            && self.cast_shadow == geometry.cast_shadow
            && self.revision.ptr_eq(&geometry.source.revision())
    }
}

#[derive(Default)]
pub(super) struct FBuildGeometry {
    pub keys: Vec<FGeometryKey>,
    pub positions: Vec<u8>,
    pub triangles: Vec<u8>,
}

impl FBuildGeometry {
    /// Recover positions from packed origin and edge vectors, preserving the original face address.
    pub(super) fn collect(input: &[rhi::FRHIRayTracingGeometry<'_>]) -> Result<Self, String> {
        let mut result = Self::default();
        let estimate = input
            .iter()
            .map(|g| g.source.bytes().len() / 16 / g.stride.max(1))
            .sum::<usize>();
        result.positions.reserve(36 * estimate);
        result.triangles.reserve(8 * estimate);
        for source in input {
            result
                .append(source)
                .map_err(|e| format!("Ray tracing primitive {}: {e}", source.primitive))?;
        }
        if result.triangles.is_empty() {
            return Err("Empty acceleration structure".into());
        }
        Ok(result)
    }

    /// Walk preorder leaf payloads without interpreting packed normal bits as positions.
    fn append(&mut self, source: &rhi::FRHIRayTracingGeometry<'_>) -> Result<(), String> {
        let stride = source.stride;
        let (rows, extra) = source.source.bytes().as_chunks::<16>();
        if !extra.is_empty() || !matches!(stride, 3 | 5) {
            return Err(format!("Invalid triangle stride {stride}"));
        }
        if rows.len() > 1usize << 31 {
            return Err(format!(
                "Ray tracing geometry exceeds 31-bit row offsets: {} rows",
                rows.len()
            ));
        }
        let flags = u32::from(!source.cast_shadow) << 31;
        let mut row = 0;
        while row < rows.len() {
            let high = rows.get(row + 1).ok_or("Incomplete hierarchy node")?;
            let n = f32::from_le_bytes([high[12], high[13], high[14], high[15]]);
            row += 2;
            if !n.is_finite()
                || n < 0.
                || n.fract() != 0.
                || n as usize > (rows.len() - row) / stride
            {
                return Err(format!("Invalid leaf size {n} at row {row}"));
            }
            for _ in 0..n as usize {
                let xyz = |index: usize| -> [f32; 3] {
                    let (v, _) = rows[index].as_chunks::<4>();
                    [
                        f32::from_le_bytes(v[0]),
                        f32::from_le_bytes(v[1]),
                        f32::from_le_bytes(v[2]),
                    ]
                };
                let a = xyz(row);
                let edge = |index: usize| -> [f32; 3] {
                    let delta = xyz(index);
                    std::array::from_fn(|i| a[i] + delta[i])
                };
                for value in [a, edge(row + 1), edge(row + 2)].into_iter().flatten() {
                    if !value.is_finite() {
                        return Err(format!("Non-finite position in row {row}"));
                    }
                    self.positions.extend_from_slice(&value.to_le_bytes());
                }
                self.triangles
                    .extend_from_slice(&source.primitive.to_le_bytes());
                let address = row as u32;
                self.triangles
                    .extend_from_slice(&(address | flags).to_le_bytes());
                row += stride;
            }
        }
        self.keys.push(FGeometryKey {
            revision: source.source.revision(),
            cast_shadow: source.cast_shadow,
            primitive: source.primitive,
            stride,
        });
        Ok(())
    }
}

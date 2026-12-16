use std::sync::Weak;

pub(super) struct FGeometryKey {
    revision: Weak<()>,
    user_data: u32,
    instance_masks: std::sync::Arc<[u8]>,
    stride: usize,
}

impl FGeometryKey {
    /// Compare weak revisions without extending the lifetime of unloaded meshes.
    pub(super) fn matches(&self, geometry: &rhi::FRHIRayTracingGeometry<'_>) -> bool {
        self.user_data == geometry.user_data
            && self.stride == geometry.stride
            && self.revision.ptr_eq(&geometry.source.revision())
            && self.instance_masks == geometry.instance_masks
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
                .map_err(|e| format!("Ray tracing segment {:#x}: {e}", source.user_data))?;
        }
        if result.triangles.is_empty() {
            return Err("Empty acceleration structure".into());
        }
        Ok(result)
    }

    /// Recover an instance mask without narrowing the source material index.
    fn triangle_mask(
        source: &rhi::FRHIRayTracingGeometry<'_>,
        rows: &[[u8; 16]],
        row: usize,
    ) -> Result<u32, String> {
        if source.stride == 5 {
            let (words, _) = rows[row + 4].as_chunks::<4>();
            let owner = u32::from_le_bytes(words[2]);
            if owner != u32::MAX {
                let mask = source.instance_masks.get(owner as usize).ok_or_else(|| {
                    format!("Missing visibility for instance {owner} at row {row}")
                })?;
                if *mask > 15 {
                    return Err(format!(
                        "Ray instance {owner} has an invalid visibility mask {mask}"
                    ));
                }
                return Ok(u32::from(*mask));
            }
        }
        Ok(7 | (((source.user_data >> 30) & 1) << 3))
    }

    /// Walk preorder leaf payloads without interpreting packed normal bits as positions.
    fn append(&mut self, source: &rhi::FRHIRayTracingGeometry<'_>) -> Result<(), String> {
        let stride = source.stride;
        let (rows, extra) = source.source.bytes().as_chunks::<16>();
        if !extra.is_empty() || !matches!(stride, 3 | 5) {
            return Err(format!("Invalid triangle stride {stride}"));
        }
        if rows.len() > 1 << 28 {
            return Err(format!(
                "Ray tracing row count {} exceeds shader addressing",
                rows.len()
            ));
        }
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
                let flags = if stride == 5 {
                    let (words, _) = rows[row + 4].as_chunks::<4>();
                    render_core::vertex::FRayTracingGeometrySegmentFlags::from_bits(
                        u32::from_le_bytes(words[3]),
                    )
                    .map_err(|e| format!("Read triangle policy at {row}: {e}"))?
                } else {
                    Default::default()
                };
                let mask = flags.visibility(
                    Self::triangle_mask(source, rows, row)
                        .map_err(|e| format!("Read instance mask for triangle {row}: {e}"))?,
                );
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
                let user_data = if flags.force_opaque() {
                    source.user_data & !(1 << 28)
                } else {
                    source.user_data
                };
                self.triangles.extend_from_slice(&user_data.to_le_bytes());
                let address = row as u32 | (mask << 28);
                self.triangles.extend_from_slice(&address.to_le_bytes());
                row += stride;
            }
        }
        self.keys.push(FGeometryKey {
            revision: source.source.revision(),
            user_data: source.user_data,
            instance_masks: std::sync::Arc::clone(&source.instance_masks),
            stride,
        });
        Ok(())
    }
}

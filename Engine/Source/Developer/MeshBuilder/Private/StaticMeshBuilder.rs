use mesh_description::FMeshDescription;
use ue_core::box_sphere_bounds::FBoxSphereBounds;

/// Immutable build rules for a single imported source model.
#[derive(Clone, Copy, Debug)]
pub struct FStaticMeshBuilder {
    pub scale: [f32; 3],
    pub remove_degenerates: bool,
    pub legacy_tangent_scaling: bool,
}

impl FStaticMeshBuilder {
    /// Test each component before applying the source build scale.
    fn points_equal(self, a: [f32; 3], b: [f32; 3]) -> bool {
        let limit = if self.remove_degenerates { 0.00002 } else { 0. };
        a.into_iter().zip(b).all(|(u, v)| (u - v).abs() <= limit)
    }

    /// Reject invalid wedge streams before compacting any of the channels.
    fn validate(self, mesh: &FMeshDescription) -> Result<(), String> {
        if self.scale.iter().any(|v| !v.is_finite() || *v == 0.) {
            return Err(format!("Invalid mesh build scale {:?}", self.scale));
        }
        let n = mesh.triangles.len();
        let streams = [
            mesh.normals.len(),
            mesh.colors.len(),
            mesh.tangents.len(),
            mesh.uv0.len(),
            mesh.polygon_groups.len(),
        ];
        for count in streams
            .into_iter()
            .chain(mesh.extra_uvs.iter().map(Vec::len))
        {
            if count != 0 && count != n {
                return Err(format!(
                    "Mesh channel length {count} differs from triangle count {n}"
                ));
            }
        }
        if let Some(&index) = mesh
            .triangles
            .iter()
            .flatten()
            .find(|&&i| i >= mesh.positions.len())
        {
            return Err(format!(
                "Mesh vertex {index} exceeds {} positions",
                mesh.positions.len()
            ));
        }
        for p in &mesh.positions {
            if p.iter().zip(self.scale).any(|(&x, s)| !(x * s).is_finite()) {
                return Err(format!("Scaled vertex {p:?} exceeds the position range"));
            }
        }
        Ok(())
    }

    /// Preserve source order across every populated face stream.
    fn retain<T>(values: &mut Vec<T>, keep: &[bool]) {
        let mut flags = keep.iter();
        values.retain(|_| flags.next() == Some(&true));
    }

    /// Discard collapsed wedges while retaining the original position index domain.
    fn filter_triangles(self, mesh: &mut FMeshDescription) {
        let mut keep = Vec::new();
        for (i, face) in mesh.triangles.iter().enumerate() {
            let [a, b, c] = face.map(|j| mesh.positions[j]);
            let valid =
                !(self.points_equal(a, b) || self.points_equal(a, c) || self.points_equal(b, c));
            if !valid && keep.is_empty() {
                keep.reserve(mesh.triangles.len());
                keep.resize(i, true);
            }
            if !valid || !keep.is_empty() {
                keep.push(valid)
            }
        }
        if keep.is_empty() {
            return;
        }
        Self::retain(&mut mesh.triangles, &keep);
        Self::retain(&mut mesh.normals, &keep);
        Self::retain(&mut mesh.tangents, &keep);
        Self::retain(&mut mesh.colors, &keep);
        Self::retain(&mut mesh.uv0, &keep);
        Self::retain(&mut mesh.polygon_groups, &keep);
        for channel in &mut mesh.extra_uvs {
            Self::retain(channel, &keep)
        }
    }

    /// Normalize a scaled basis vector using the mesh builder's squared-length threshold.
    fn basis(self, mut axis: [f32; 3], inverse: bool) -> [f32; 3] {
        for (v, s) in axis.iter_mut().zip(self.scale) {
            *v = if inverse { *v / s } else { *v * s };
        }
        let [x, y, z] = axis;
        let squared = x * x + y * y + z * z;
        if squared > 1e-8 {
            let inv = squared.sqrt().recip();
            axis = axis.map(|v| v * inv);
        }
        axis
    }

    /// Apply the inverse transpose to normals and preserve the handedness of the scaled frame.
    fn scale_basis(self, mesh: &mut FMeshDescription) {
        for normal in mesh.normals.as_flattened_mut() {
            *normal = self.basis(*normal, true);
        }
        let sign = self.scale.into_iter().map(f32::signum).product::<f32>();
        for [x, y, z, w] in mesh.tangents.as_flattened_mut() {
            [*x, *y, *z] = self.basis([*x, *y, *z], self.legacy_tangent_scaling);
            *w *= sign;
        }
    }

    /// Measure the scaled render vertices without admitting unused imported positions.
    fn source_mesh_bounds(mesh: &FMeshDescription) -> Option<FBoxSphereBounds> {
        let mut used = mesh.triangles.iter().flatten().map(|&i| mesh.positions[i]);
        let start = used.next()?;
        let mut min = start;
        let mut max = start;
        for p in used {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        let origin: [f32; 3] = std::array::from_fn(|i| (min[i] + max[i]) * 0.5);
        let box_extent: [f32; 3] = std::array::from_fn(|i| (max[i] - min[i]) * 0.5);
        let radius_squared = mesh
            .triangles
            .iter()
            .flatten()
            .map(|&i| {
                let [x, y, z]: [f32; 3] = std::array::from_fn(|j| mesh.positions[i][j] - origin[j]);
                x * x + y * y + z * z
            })
            .fold(0f32, f32::max);
        Some(FBoxSphereBounds {
            origin: origin.map(f64::from),
            box_extent: box_extent.map(f64::from),
            sphere_radius: f64::from(radius_squared.sqrt()),
        })
    }

    /// Prepare the surface and derived streams before position or tangent quantization.
    pub fn build_vertex_buffer(
        self,
        mesh: &mut FMeshDescription,
        need_tangents: bool,
    ) -> Result<Option<FBoxSphereBounds>, String> {
        self.validate(mesh)
            .map_err(|e| format!("Check mesh build inputs: {e}"))?;
        self.filter_triangles(mesh);
        if self.scale != [1.; 3] {
            for position in &mut mesh.positions {
                for (v, scale) in position.iter_mut().zip(self.scale) {
                    *v *= scale
                }
            }
            if need_tangents {
                self.scale_basis(mesh)
            }
        }
        Ok(Self::source_mesh_bounds(mesh))
    }
}

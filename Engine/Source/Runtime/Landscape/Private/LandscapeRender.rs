use super::FLandscapeComponentDataInterface;
use mesh_description::FMeshDescription;

impl FLandscapeComponentDataInterface<'_> {
    /// Triangulate the authored grid at a subsection LOD while preserving all tile borders.
    pub fn mesh(&self, base: [i32; 2], lod: u32) -> Result<FMeshDescription, String> {
        let subsection = self.subsection;
        let level = (subsection + 1)
            .checked_shr(lod)
            .filter(|n| *n >= 2)
            .ok_or_else(|| format!("Invalid landscape LOD {lod}"))?
            - 1;
        let quads = self.quads / subsection * level;
        let side = quads + 1;
        let count = side * side;
        let mut mesh = FMeshDescription::default();
        mesh.positions.reserve(count);
        let mut normals = Vec::with_capacity(count);
        let mut tangents = Vec::with_capacity(count);
        let mut uv = Vec::with_capacity(count);
        for y in 0..side {
            for x in 0..side {
                let [u, v] = [x, y].map(|i| i as f32 * subsection as f32 / level as f32);
                let sample = self
                    .vertex(u.round() as usize, v.round() as usize)
                    .ok_or("Missing height sample")?;
                let [nx, _, nz] = sample.normal;
                let length = nx.hypot(nz);
                let tangent = if length > 0. {
                    [nz / length, 0., -nx / length, 1.]
                } else {
                    [1., 0., 0., 1.]
                };
                let pos = [base[0] as f32 + u, base[1] as f32 + v, sample.height];
                mesh.positions.push(pos);
                uv.push([pos[0], pos[1]]);
                normals.push(sample.normal);
                tangents.push(tangent);
            }
        }
        mesh.materials.push("Landscape".into());
        mesh.triangles.reserve(2 * quads * quads);
        for y in 0..quads {
            for x in 0..quads {
                let a = y * side + x;
                for indices in [[a, a + side + 1, a + 1], [a, a + side, a + side + 1]] {
                    mesh.triangles.push(indices);
                    mesh.normals.push(indices.map(|i| normals[i]));
                    mesh.tangents.push(indices.map(|i| tangents[i]));
                    mesh.uv0.push(indices.map(|i| uv[i]));
                    mesh.polygon_groups.push(0);
                }
            }
        }
        Ok(mesh)
    }
}

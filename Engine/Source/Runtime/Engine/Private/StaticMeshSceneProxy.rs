use super::{FMaterialResource, FStaticMeshInstance, FStaticMeshSection, Triangle};
use crate::material_compiler::{FMaterialVertexParameters, FMaterialVertexShader};
use geometry_core::TMeshAABBTree3;

type Vector = [f32; 3];
type TexCoords = [[f32; 2]; 3];
type Replacement<'a> = Option<(usize, Option<&'a FMaterialResource>)>;

pub(super) struct FDisplacedMesh {
    faces: Vec<Triangle>,
    tree: TMeshAABBTree3,
    center: Vector,
    size: Vector,
}

impl FDisplacedMesh {
    /// Resolve a pending slot override before committing any change to the component.
    fn shader<'a>(
        section: &'a FStaticMeshSection,
        replacement: Replacement<'a>,
    ) -> Option<&'a FMaterialVertexShader> {
        let resource = match replacement {
            Some((index, next)) if section.material_index == Some(index) => next?,
            _ => section.surface.as_ref()?.as_ref().ok()?,
        };
        resource.program.as_ref()?.vertex_shader.as_deref()
    }

    /// Deform only the affected polygon groups and leave the collision hierarchy intact.
    pub(super) fn build(
        sections: &[FStaticMeshSection],
        faces: &[Triangle],
        normals: &[Triangle],
        uv: &[TexCoords],
        center: Vector,
        size: Vector,
        replacement: Replacement<'_>,
    ) -> Result<Option<Self>, String> {
        let mut output = None;
        let radius = 0.5 * size[0].hypot(size[1]).hypot(size[2]);
        for section in sections {
            let Some(shader) = Self::shader(section, replacement) else {
                continue;
            };
            let vertices = output.get_or_insert_with(|| faces.to_vec());
            let mut registers = shader.registers();
            for &index in section.triangles() {
                let triangle = faces
                    .get(index)
                    .ok_or_else(|| format!("Missing triangle {index}"))?;
                let normal = normals
                    .get(index)
                    .copied()
                    .unwrap_or_else(|| [Self::normal(*triangle); 3]);
                let corners = uv.get(index).copied().unwrap_or_default();
                for (corner, &position) in triangle.iter().enumerate() {
                    let input = FMaterialVertexParameters {
                        position,
                        normal: normal[corner],
                        uv: corners[corner],
                        center,
                        radius,
                    };
                    vertices[index][corner] =
                        shader.position(input, &mut registers).map_err(|e| {
                            format!(
                                "Group {} triangle {index} corner {corner}: {e}",
                                section.polygon_group
                            )
                        })?;
                }
            }
        }
        let Some(faces) = output else {
            return Ok(None);
        };
        let tree = TMeshAABBTree3::build(&faces);
        let root = tree.nodes.first().ok_or("Empty deformed hierarchy")?;
        let center = std::array::from_fn(|i| root.min[i] * 0.5 + root.max[i] * 0.5);
        let size: Vector = std::array::from_fn(|i| root.max[i] - root.min[i]);
        if !size.iter().all(|x| x.is_finite()) {
            return Err("Invalid displaced mesh extent".into());
        }
        Ok(Some(Self {
            faces,
            tree,
            center,
            size,
        }))
    }

    /// Recover a face normal for source models lacking per-corner normals.
    fn normal([a, b, c]: Triangle) -> Vector {
        let x: Vector = std::array::from_fn(|i| b[i] - a[i]);
        let y: Vector = std::array::from_fn(|i| c[i] - a[i]);
        let n = [
            x[1] * y[2] - x[2] * y[1],
            x[2] * y[0] - x[0] * y[2],
            x[0] * y[1] - x[1] * y[0],
        ];
        let len = n[0].hypot(n[1]).hypot(n[2]);
        if len > 0. {
            n.map(|v| v / len)
        } else {
            [0.; 3]
        }
    }
}

impl FStaticMeshInstance {
    /// Evaluate new section bindings before changing the previous render data.
    pub(super) fn prepare_displacement(
        &mut self,
        sections: &[FStaticMeshSection],
        replacement: Replacement<'_>,
    ) -> Result<(), String> {
        let next = FDisplacedMesh::build(
            sections,
            &self.faces,
            &self.normals,
            &self.uv0,
            self.center,
            self.size,
            replacement,
        )
        .map_err(|e| format!("Evaluate vertex shader on {}: {e}", self.package))?;
        self.install_displacement(next);
        Ok(())
    }

    /// Drop all geometry caches together when the rendered positions change.
    pub(super) fn install_displacement(&mut self, next: Option<FDisplacedMesh>) {
        if self.displaced.is_none() && next.is_none() {
            return;
        }
        self.displaced = next;
        self.positions.take();
        self.packed.take();
        self.position_revision = self.position_revision.wrapping_add(1);
        self.resident_revision = self.position_revision;
        for section in &mut self.sections {
            section.invalidate();
        }
    }

    /// Report whether the render proxy has independent vertex data.
    pub fn is_displaced(&self) -> bool {
        self.displaced.is_some()
    }

    /// Return the positions consumed by rasterization, hit proxies and ray tracing.
    pub fn render_faces(&self) -> &[Triangle] {
        self.displaced.as_ref().map_or(&self.faces, |d| &d.faces)
    }

    /// Use material-dependent bounds for view frustum and shadow caster culling.
    pub fn render_bounds(&self) -> (Vector, Vector) {
        self.displaced
            .as_ref()
            .map_or((self.center, self.size), |d| (d.center, d.size))
    }

    /// Select the hierarchy built from the exact geometry packed for traversal.
    pub(super) fn render_tree(&self) -> &TMeshAABBTree3 {
        self.displaced.as_ref().map_or(&self.tree, |d| &d.tree)
    }
}

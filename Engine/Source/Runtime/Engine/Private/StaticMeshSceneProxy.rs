use super::{FMaterialResource, FStaticMeshInstance, FStaticMeshSection, Triangle};
use crate::material_compiler::{FMaterialVertexParameters, FMaterialVertexShader};
use geometry_core::TMeshAABBTree3;
use ue_core::transform::FTransform;

type Vector = [f32; 3];
type TexCoords = [[f32; 2]; 3];
type Replacement<'a> = Option<(usize, Option<&'a FMaterialResource>)>;

/// Evaluate one draw against immutable source geometry with a private register file.
pub struct FDynamicMeshVertexFactory<'a> {
    shader: &'a FMaterialVertexShader,
    registers: Vec<Vector>,
    clock: [f32; 2],
    center: Vector,
    radius: f32,
    transform: FTransform,
    camera_origin: Vector,
    view_axes: [Vector; 3],
}

impl<'a> FDynamicMeshVertexFactory<'a> {
    /// Bind the source bounds, transform, and the current view's game and real clocks once per draw.
    pub(super) fn new(
        shader: &'a FMaterialVertexShader,
        center: Vector,
        size: Vector,
        transform: FTransform,
        camera_origin: Vector,
        view_axes: [Vector; 3],
        clock: [f32; 2],
    ) -> Self {
        Self {
            shader,
            registers: shader.registers(),
            clock,
            center,
            radius: 0.5 * size[0].hypot(size[1]).hypot(size[2]),
            transform,
            camera_origin,
            view_axes,
        }
    }

    /// Run world position offset on all three corners before building the raster stream.
    pub fn triangle(
        &mut self,
        face: Triangle,
        normals: Option<Triangle>,
        uv: Option<TexCoords>,
        colors: Option<[[u8; 4]; 3]>,
    ) -> Result<Triangle, String> {
        let normal = normals.unwrap_or_else(|| [FDisplacedMesh::normal(face); 3]);
        let corners = uv.unwrap_or_default();
        let vertex_colors = colors.unwrap_or([[255; 4]; 3]);
        let mut result = face;
        for (corner, position) in result.iter_mut().enumerate() {
            let input = FMaterialVertexParameters {
                position: *position,
                normal: normal[corner],
                uv: corners[corner],
                color: vertex_colors[corner].map(|c| f32::from(c) / 255.),
                transform: self.transform,
                camera_origin: self.camera_origin,
                view_axes: self.view_axes,
                center: self.center,
                radius: self.radius,
            };
            *position = self
                .shader
                .position(input, &mut self.registers, self.clock)
                .map_err(|e| format!("World position offset at corner {corner}: {e}"))?;
        }
        Ok(result)
    }
}

pub(super) struct FDisplacementSource<'a> {
    pub(super) sections: &'a [FStaticMeshSection],
    pub(super) faces: &'a [Triangle],
    pub(super) normals: &'a [Triangle],
    pub(super) uv: &'a [TexCoords],
    pub(super) colors: &'a [[[u8; 4]; 3]],
    pub(super) center: Vector,
    pub(super) size: Vector,
    pub(super) transform: FTransform,
}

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
        source: FDisplacementSource<'_>,
        replacement: Replacement<'_>,
    ) -> Result<Option<Self>, String> {
        let FDisplacementSource {
            sections,
            faces,
            normals,
            uv,
            colors,
            center,
            size,
            transform,
        } = source;
        let mut output = None;
        for section in sections {
            let Some(shader) = Self::shader(section, replacement) else {
                continue;
            };
            if shader.is_dynamic() || shader.view_dependent() {
                continue;
            }
            let vertices = output.get_or_insert_with(|| faces.to_vec());
            let mut draw = FDynamicMeshVertexFactory::new(
                shader,
                center,
                size,
                transform,
                [0.; 3],
                [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                [0.; 2],
            );
            for &index in section.triangles() {
                let triangle = faces
                    .get(index)
                    .ok_or_else(|| format!("Missing triangle {index}"))?;
                vertices[index] = draw
                    .triangle(
                        *triangle,
                        normals.get(index).copied(),
                        uv.get(index).copied(),
                        colors.get(index).copied(),
                    )
                    .map_err(|e| {
                        format!("Group {} triangle {index}: {e}", section.polygon_group)
                    })?;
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
            FDisplacementSource {
                sections,
                faces: &self.faces,
                normals: &self.normals,
                uv: &self.uv0,
                colors: &self.vertex_colors,
                center: self.center,
                size: self.size,
                transform: self.transform,
            },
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

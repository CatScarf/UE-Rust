use super::{
    FMaterialResource, FStaticMeshInstance, FStaticMeshSection, FTangentTriangle, Triangle,
};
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
    local_bounds: [Vector; 2],
    transform: FTransform,
    camera_origin: Vector,
    view_axes: [Vector; 3],
}

impl<'a> FDynamicMeshVertexFactory<'a> {
    /// Assemble per-corner UV0..UV7 arrays from UV0 and extra UV streams.
    pub(super) fn corner_uvs(
        uv0: &[TexCoords],
        extra_uvs: &[Vec<TexCoords>],
        triangle: usize,
    ) -> [[[f32; 2]; 8]; 3] {
        std::array::from_fn(|corner| {
            std::array::from_fn(|channel| {
                let stream = if channel == 0 {
                    uv0
                } else {
                    extra_uvs.get(channel - 1).map_or(&[][..], Vec::as_slice)
                };
                stream.get(triangle).map_or([0.; 2], |tri| tri[corner])
            })
        })
    }

    /// Bind the source bounds, transform, and the current view's game and real clocks once per draw.
    pub(super) fn new(
        shader: &'a FMaterialVertexShader,
        bounds: (Vector, Vector, [Vector; 2]),
        transform: FTransform,
        camera_origin: Vector,
        view_axes: [Vector; 3],
        clock: [f32; 2],
    ) -> Self {
        let (center, size, local_bounds) = bounds;
        Self {
            shader,
            registers: shader.registers(),
            clock,
            center,
            radius: 0.5 * size[0].hypot(size[1]).hypot(size[2]),
            local_bounds,
            transform,
            camera_origin,
            view_axes,
        }
    }

    /// Build vertex parameters for a single triangle corner evaluation.
    fn params(
        &self,
        position: Vector,
        normal: Vector,
        tangent: [f32; 4],
        uvs: [[f32; 2]; 8],
        color: [u8; 4],
    ) -> FMaterialVertexParameters {
        FMaterialVertexParameters {
            position,
            normal,
            tangent,
            uvs,
            color: color.map(|c| f32::from(c) / 255.),
            transform: self.transform,
            camera_origin: self.camera_origin,
            view_axes: self.view_axes,
            center: self.center,
            radius: self.radius,
            local_bounds: self.local_bounds,
        }
    }

    /// Run world position offset on all three corners before building the raster stream.
    pub fn triangle(
        &mut self,
        face: Triangle,
        normals: Option<Triangle>,
        tangents: Option<FTangentTriangle>,
        uvs: [[[f32; 2]; 8]; 3],
        colors: Option<[[u8; 4]; 3]>,
    ) -> Result<Triangle, String> {
        let normal = normals.unwrap_or_else(|| [FDisplacedMesh::normal(face); 3]);
        let tangent = tangents.unwrap_or([[0.; 4]; 3]);
        let vertex_colors = colors.unwrap_or([[255; 4]; 3]);
        let mut result = face;
        for (corner, position) in result.iter_mut().enumerate() {
            let input = self.params(
                *position,
                normal[corner],
                tangent[corner],
                uvs[corner],
                vertex_colors[corner],
            );
            *position = self
                .shader
                .position(input, &mut self.registers, self.clock)
                .map_err(|e| format!("World position offset at corner {corner}: {e}"))?;
        }
        Ok(result)
    }

    /// Evaluate a CustomizedUVs channel across all three corners of one triangle.
    pub fn uv_triangle(
        &mut self,
        face: Triangle,
        normals: Option<Triangle>,
        tangents: Option<FTangentTriangle>,
        uvs: [[[f32; 2]; 8]; 3],
        colors: Option<[[u8; 4]; 3]>,
    ) -> Result<TexCoords, String> {
        let normal = normals.unwrap_or_else(|| [FDisplacedMesh::normal(face); 3]);
        let tangent = tangents.unwrap_or([[0.; 4]; 3]);
        let vertex_colors = colors.unwrap_or([[255; 4]; 3]);
        let mut result = [[0.; 2]; 3];
        for corner in 0..3 {
            let input = self.params(
                face[corner],
                normal[corner],
                tangent[corner],
                uvs[corner],
                vertex_colors[corner],
            );
            let [u, v, _] = self
                .shader
                .position(input, &mut self.registers, self.clock)
                .map_err(|e| format!("CustomizedUVs at corner {corner}: {e}"))?;
            result[corner] = [u, v];
        }
        Ok(result)
    }
}

pub(super) struct FDisplacementSource<'a> {
    pub(super) sections: &'a [FStaticMeshSection],
    pub(super) faces: &'a [Triangle],
    pub(super) normals: &'a [Triangle],
    pub(super) tangents: &'a [FTangentTriangle],
    pub(super) uv: &'a [TexCoords],
    pub(super) extra_uvs: &'a [Vec<TexCoords>],
    pub(super) colors: &'a [[[u8; 4]; 3]],
    pub(super) center: Vector,
    pub(super) size: Vector,
    pub(super) local_bounds: [Vector; 2],
    pub(super) transform: FTransform,
}

pub(super) struct FDisplacedMesh {
    faces: Option<Vec<Triangle>>,
    tree: Option<TMeshAABBTree3>,
    bounds: Option<(Vector, Vector)>,
    customized_uvs: [Option<Vec<TexCoords>>; 8],
}

impl FDisplacedMesh {
    /// Resolve the bound material resource for a mesh section.
    fn resource<'a>(
        section: &'a FStaticMeshSection,
        replacement: Replacement<'a>,
    ) -> Option<&'a FMaterialResource> {
        match replacement {
            Some((index, next)) if section.material_index == Some(index) => next,
            _ => section.surface.as_ref()?.as_ref().ok(),
        }
    }

    /// Evaluate static CustomizedUVs streams for a single mesh section.
    fn build_section_uvs(
        section: &FStaticMeshSection,
        program: &crate::material_compiler::FMaterialProgram,
        source: &FDisplacementSource<'_>,
        output: &mut [Option<Vec<TexCoords>>; 8],
    ) -> Result<(), String> {
        for (channel, uv_shader) in &program.customized_uvs {
            if uv_shader.is_dynamic() || uv_shader.view_dependent() {
                continue;
            }
            let stream = output
                .get_mut(usize::from(*channel))
                .ok_or_else(|| format!("Invalid CustomizedUVs channel {channel}"))?
                .get_or_insert_with(|| source.uv.to_vec());
            if stream.len() < source.faces.len() {
                stream.resize(source.faces.len(), [[0.; 2]; 3]);
            }
            let mut draw = FDynamicMeshVertexFactory::new(
                uv_shader,
                (source.center, source.size, source.local_bounds),
                source.transform,
                [0.; 3],
                [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                [0.; 2],
            );
            for &index in section.triangles() {
                let tri = source
                    .faces
                    .get(index)
                    .ok_or_else(|| format!("Missing triangle {index}"))?;
                let uvs = FDynamicMeshVertexFactory::corner_uvs(source.uv, source.extra_uvs, index);
                stream[index] = draw
                    .uv_triangle(
                        *tri,
                        source.normals.get(index).copied(),
                        source.tangents.get(index).copied(),
                        uvs,
                        source.colors.get(index).copied(),
                    )
                    .map_err(|e| {
                        format!("Group {} triangle {index}: {e}", section.polygon_group)
                    })?;
            }
        }
        Ok(())
    }

    /// Deform only the affected polygon groups and leave the collision hierarchy intact.
    pub(super) fn build(
        source: FDisplacementSource<'_>,
        replacement: Replacement<'_>,
    ) -> Result<Option<Self>, String> {
        let mut output_faces = None;
        let mut customized_uvs: [Option<Vec<TexCoords>>; 8] = Default::default();
        for section in source.sections {
            let Some(resource) = Self::resource(section, replacement) else {
                continue;
            };
            let Some(program) = resource.program.as_ref() else {
                continue;
            };
            Self::build_section_uvs(section, program, &source, &mut customized_uvs)?;
            let Some(shader) = program.vertex_shader.as_deref() else {
                continue;
            };
            if shader.is_dynamic() || shader.view_dependent() {
                continue;
            }
            let vertices = output_faces.get_or_insert_with(|| source.faces.to_vec());
            let mut draw = FDynamicMeshVertexFactory::new(
                shader,
                (source.center, source.size, source.local_bounds),
                source.transform,
                [0.; 3],
                [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                [0.; 2],
            );
            for &index in section.triangles() {
                let triangle = source
                    .faces
                    .get(index)
                    .ok_or_else(|| format!("Missing triangle {index}"))?;
                let uvs = FDynamicMeshVertexFactory::corner_uvs(source.uv, source.extra_uvs, index);
                vertices[index] = draw
                    .triangle(
                        *triangle,
                        source.normals.get(index).copied(),
                        source.tangents.get(index).copied(),
                        uvs,
                        source.colors.get(index).copied(),
                    )
                    .map_err(|e| {
                        format!("Group {} triangle {index}: {e}", section.polygon_group)
                    })?;
            }
        }
        if output_faces.is_none() && customized_uvs.iter().all(Option::is_none) {
            return Ok(None);
        }
        let (tree, bounds) = if let Some(ref faces) = output_faces {
            let tree = TMeshAABBTree3::build(faces);
            let root = tree.nodes.first().ok_or("Empty deformed hierarchy")?;
            let center = std::array::from_fn(|i| root.min[i] * 0.5 + root.max[i] * 0.5);
            let size: Vector = std::array::from_fn(|i| root.max[i] - root.min[i]);
            if !size.iter().all(|x| x.is_finite()) {
                return Err("Invalid displaced mesh extent".into());
            }
            (Some(tree), Some((center, size)))
        } else {
            (None, None)
        };
        Ok(Some(Self {
            faces: output_faces,
            tree,
            bounds,
            customized_uvs,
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
                tangents: &self.tangents,
                uv: &self.uv0,
                extra_uvs: &self.extra_uvs,
                colors: &self.vertex_colors,
                center: self.center,
                size: self.size,
                local_bounds: self.local_bounds,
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

    /// Report whether the render proxy has independent vertex position data.
    pub fn is_displaced(&self) -> bool {
        self.displaced.as_ref().is_some_and(|d| d.faces.is_some())
    }

    /// Return a static CustomizedUVs override stream when present on this proxy.
    pub(super) fn customized_uv(&self, channel: u8) -> Option<&[TexCoords]> {
        self.displaced
            .as_ref()?
            .customized_uvs
            .get(usize::from(channel))?
            .as_deref()
    }

    /// Return the positions consumed by rasterization, hit proxies and ray tracing.
    pub fn render_faces(&self) -> &[Triangle] {
        self.displaced
            .as_ref()
            .and_then(|d| d.faces.as_deref())
            .unwrap_or(&self.faces)
    }

    /// Use material-dependent bounds for view frustum and shadow caster culling.
    pub fn render_bounds(&self) -> (Vector, Vector) {
        self.displaced
            .as_ref()
            .and_then(|d| d.bounds)
            .unwrap_or((self.center, self.size))
    }

    /// Select the hierarchy built from the exact geometry packed for traversal.
    pub(super) fn render_tree(&self) -> &TMeshAABBTree3 {
        self.displaced
            .as_ref()
            .and_then(|d| d.tree.as_ref())
            .unwrap_or(&self.tree)
    }
}

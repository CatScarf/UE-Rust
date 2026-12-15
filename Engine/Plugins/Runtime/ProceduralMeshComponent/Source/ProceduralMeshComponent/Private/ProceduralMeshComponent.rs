use mesh_description::FMeshDescription;

#[path = "KismetProceduralMeshLibrary.rs"]
mod library;
#[path = "ProceduralMeshSlice.rs"]
mod slice;
pub use slice::{EProcMeshSliceCapOption, FProcMeshSlice};
#[path = "ProceduralMeshSerialization.rs"]
mod serialization;
pub use library::UKismetProceduralMeshLibrary;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FProcMeshTangent {
    pub tangent_x: [f64; 3],
    pub flip_tangent_y: bool,
}

impl Default for FProcMeshTangent {
    /// Use the native positive X direction for uninitialized tangent streams.
    fn default() -> Self {
        Self {
            tangent_x: [1., 0., 0.],
            flip_tangent_y: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FProcMeshVertex {
    pub position: [f64; 3],
    pub normal: [f64; 3],
    pub tangent: FProcMeshTangent,
    pub color: [u8; 4],
    pub uv: [[f64; 2]; 4],
}

impl Default for FProcMeshVertex {
    /// Initialize optional streams to the native values used by CreateMeshSection.
    fn default() -> Self {
        Self {
            position: [0.; 3],
            normal: [0., 0., 1.],
            tangent: Default::default(),
            color: [255; 4],
            uv: [[0.; 2]; 4],
        }
    }
}

#[derive(Default)]
pub struct FProcMeshStreams<'a> {
    pub positions: &'a [[f64; 3]],
    pub normals: &'a [[f64; 3]],
    pub tangents: &'a [FProcMeshTangent],
    pub colors: &'a [[u8; 4]],
    pub uv: [&'a [[f64; 2]]; 4],
}

impl FProcMeshStreams<'_> {
    /// Reject coordinates which cannot be represented in the GPU vertex stream.
    fn validate(&self) -> Result<(), String> {
        let count = self.positions.len();
        let finite = |v: &f64| (*v as f32).is_finite();
        if !self.positions.iter().flatten().all(finite)
            || (self.normals.len() == count && !self.normals.iter().flatten().all(finite))
            || (self.tangents.len() == count
                && self
                    .tangents
                    .iter()
                    .any(|t| !t.tangent_x.iter().all(finite)))
            || self
                .uv
                .iter()
                .any(|layer| layer.len() == count && !layer.iter().flatten().all(finite))
        {
            return Err("Nonfinite procedural mesh stream".into());
        }
        Ok(())
    }

    /// Apply only complete attribute streams and preserve omitted attributes on updates.
    fn write(&self, vertices: &mut [FProcMeshVertex]) {
        let n = vertices.len();
        for (i, v) in vertices.iter_mut().enumerate() {
            v.position = self.positions[i];
            if self.normals.len() == n {
                v.normal = self.normals[i]
            }
            if self.tangents.len() == n {
                v.tangent = self.tangents[i]
            }
            if self.colors.len() == n {
                v.color = self.colors[i]
            }
            for (dst, src) in v.uv.iter_mut().zip(self.uv) {
                if src.len() == n {
                    *dst = src[i]
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct FProcMeshSection {
    vertices: Vec<FProcMeshVertex>,
    triangles: Vec<[usize; 3]>,
    collision: bool,
    visible: bool,
    bounds: Option<[[f64; 3]; 2]>,
}

impl Default for FProcMeshSection {
    /// Start with an empty visible section and no collision geometry.
    fn default() -> Self {
        Self {
            vertices: Vec::new(),
            triangles: Vec::new(),
            collision: false,
            visible: true,
            bounds: None,
        }
    }
}

impl FProcMeshSection {
    /// Expose the indexed local-space vertices without invalidating the cached bounds.
    pub fn vertices(&self) -> &[FProcMeshVertex] {
        &self.vertices
    }

    /// Return triangle indices in authored winding order.
    pub fn triangles(&self) -> &[[usize; 3]] {
        &self.triangles
    }

    /// Check rendering visibility independently of collision participation.
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Identify faces available for physics cooking.
    pub fn collision_enabled(&self) -> bool {
        self.collision
    }

    /// Return the local extrema of every supplied vertex, including unused vertices.
    pub fn bounds(&self) -> Option<[[f64; 3]; 2]> {
        self.bounds
    }

    /// Recompute local bounds after creation, deserialization or a vertex update.
    fn refit(&mut self) {
        self.bounds = self.vertices.first().map(|first| {
            let mut lo = first.position;
            let mut hi = lo;
            for v in &self.vertices[1..] {
                for i in 0..3 {
                    lo[i] = lo[i].min(v.position[i]);
                    hi[i] = hi[i].max(v.position[i]);
                }
            }
            [lo, hi]
        })
    }
}

#[derive(Clone, Debug)]
pub struct UProceduralMeshComponent {
    sections: Vec<FProcMeshSection>,
    pub use_complex_as_simple: bool,
}

impl Default for UProceduralMeshComponent {
    /// Use generated triangle collision for simple queries unless a component opts out.
    fn default() -> Self {
        Self {
            sections: Vec::new(),
            use_complex_as_simple: true,
        }
    }
}

pub struct FProcMeshSceneProxy {
    pub mesh: FMeshDescription,
    pub colors: Vec<[[u8; 4]; 3]>,
    pub spans: Vec<(usize, bool)>,
}

impl UProceduralMeshComponent {
    /// Keep the slot number stable across visibility changes and section removal.
    pub fn sections(&self) -> &[FProcMeshSection] {
        &self.sections
    }

    /// Create or replace an indexed section after validating the complete request.
    pub fn create_mesh_section(
        &mut self,
        index: usize,
        streams: FProcMeshStreams<'_>,
        indices: &[i32],
        collision: bool,
    ) -> Result<(), String> {
        streams
            .validate()
            .map_err(|e| format!("Create section {index}: {e}"))?;
        let mut section = FProcMeshSection {
            collision,
            vertices: vec![FProcMeshVertex::default(); streams.positions.len()],
            ..Default::default()
        };
        streams.write(&mut section.vertices);
        if let Some(last) = section.vertices.len().checked_sub(1) {
            for chunk in indices.as_chunks::<3>().0 {
                let mut face = [0usize; 3];
                for (dst, src) in face.iter_mut().zip(chunk) {
                    *dst = usize::try_from(*src)
                        .map_err(|e| format!("Section {index} vertex {src}: {e}"))?
                        .min(last);
                }
                let [a, b, c] = face;
                if a != b && b != c && a != c {
                    section.triangles.push(face)
                }
            }
        }
        section.refit();
        self.set_proc_mesh_section(index, section)
            .map_err(|e| format!("Install mesh section: {e}"))
    }

    /// Install an already indexed section and retain its collision and visibility settings.
    pub fn set_proc_mesh_section(
        &mut self,
        index: usize,
        section: FProcMeshSection,
    ) -> Result<(), String> {
        if index >= self.sections.len() {
            let length = index.checked_add(1).ok_or("Section index overflow")?;
            self.sections
                .try_reserve(length - self.sections.len())
                .map_err(|e| format!("Reserve {length} sections: {e}"))?;
            self.sections.resize_with(length, Default::default)
        }
        self.sections[index] = section;
        Ok(())
    }

    /// Update vertex attributes without changing topology or the number of vertices.
    pub fn update_mesh_section(
        &mut self,
        index: usize,
        streams: FProcMeshStreams<'_>,
    ) -> Result<(), String> {
        let section = self
            .sections
            .get_mut(index)
            .ok_or_else(|| format!("Missing procedural section {index}"))?;
        if section.vertices.len() != streams.positions.len() {
            return Err(format!(
                "Vertex count changed for procedural section {index}"
            ));
        }
        streams
            .validate()
            .map_err(|e| format!("Update section {index}: {e}"))?;
        streams.write(&mut section.vertices);
        section.refit();
        Ok(())
    }

    /// Change visibility without releasing the source arrays.
    pub fn set_mesh_section_visible(&mut self, index: usize, visible: bool) {
        if let Some(section) = self.sections.get_mut(index) {
            section.visible = visible
        }
    }

    /// Release one section while keeping material indices stable.
    pub fn clear_mesh_section(&mut self, index: usize) {
        if let Some(section) = self.sections.get_mut(index) {
            *section = Default::default()
        }
    }

    /// Release every vertex and index buffer owned by this component.
    pub fn clear_all_mesh_sections(&mut self) {
        self.sections.clear()
    }

    /// Convert visible sections to the shared indexed geometry and material layout.
    pub fn scene_proxy(&self) -> FProcMeshSceneProxy {
        let mut mesh = FMeshDescription::default();
        mesh.extra_uvs.resize_with(3, Vec::new);
        let mut colors = Vec::new();
        let mut spans = Vec::new();
        for (slot, section) in self.sections.iter().enumerate() {
            mesh.materials.push(format!("Section_{slot}"));
            if !section.visible || section.triangles.is_empty() {
                continue;
            }
            let first = mesh.positions.len();
            mesh.positions.extend(
                section
                    .vertices
                    .iter()
                    .map(|v| v.position.map(|x| x as f32)),
            );
            for face in &section.triangles {
                let corners = face.map(|i| section.vertices[i]);
                mesh.triangles.push(face.map(|i| first + i));
                mesh.polygon_groups.push(slot);
                mesh.normals
                    .push(corners.map(|v| v.normal.map(|x| x as f32)));
                mesh.tangents.push(corners.map(|v| {
                    let [x, y, z] = v.tangent.tangent_x.map(|x| x as f32);
                    [x, y, z, if v.tangent.flip_tangent_y { -1. } else { 1. }]
                }));
                mesh.uv0.push(corners.map(|v| v.uv[0].map(|x| x as f32)));
                for (i, stream) in mesh.extra_uvs.iter_mut().enumerate() {
                    stream.push(corners.map(|v| v.uv[i + 1].map(|x| x as f32)));
                }
                colors.push(corners.map(|v| v.color));
            }
            spans.push((section.triangles.len(), section.collision));
        }
        FProcMeshSceneProxy {
            mesh,
            colors,
            spans,
        }
    }
}

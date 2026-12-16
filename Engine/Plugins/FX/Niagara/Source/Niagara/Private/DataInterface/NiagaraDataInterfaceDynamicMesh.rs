/// Section descriptor matching UE `FNiagaraDynamicMeshSection`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDynamicMeshSection {
    pub num_triangles: i32,
    pub material_index: i32,
}

/// Vertex attributes stored inside `FNDIDynamicMeshInstanceData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraDynamicMeshVertex {
    pub position: [f32; 3],
    pub tangent_x: [f32; 3],
    pub tangent_y: [f32; 3],
    pub tangent_z: [f32; 3],
    pub color: [f32; 4],
    pub tex_coords: Vec<[f32; 2]>,
}

impl Default for FNiagaraDynamicMeshVertex {
    /// Construct a default vertex at the origin with identity tangent basis and white color.
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            tangent_x: [1.0, 0.0, 0.0],
            tangent_y: [0.0, 1.0, 0.0],
            tangent_z: [0.0, 0.0, 1.0],
            color: [1.0, 1.0, 1.0, 1.0],
            tex_coords: Vec::new(),
        }
    }
}

/// Axis-aligned local bounding box for generated dynamic meshes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FDynamicMeshBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Default for FDynamicMeshBounds {
    /// Return UE 6 default bounds `[-100, 100]^3`.
    fn default() -> Self {
        Self {
            min: [-100.0, -100.0, -100.0],
            max: [100.0, 100.0, 100.0],
        }
    }
}

/// Per-instance procedural geometry buffer for `UNiagaraDataInterfaceDynamicMesh`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIDynamicMeshInstanceData {
    pub sections: Vec<FNiagaraDynamicMeshSection>,
    pub section_triangles: Vec<Vec<[u32; 3]>>,
    pub vertices: Vec<FNiagaraDynamicMeshVertex>,
    pub num_tex_coords: usize,
    pub b_has_colors: bool,
    pub b_has_tangent_basis: bool,
    pub local_bounds: FDynamicMeshBounds,
}

impl FNDIDynamicMeshInstanceData {
    /// Resize vertex buffer and attribute streams matching `set_mesh_properties`.
    pub fn set_mesh_properties(
        &mut self,
        num_vertices: usize,
        num_tex_coords: usize,
        b_has_colors: bool,
        b_has_tangent_basis: bool,
    ) {
        self.num_tex_coords = num_tex_coords;
        self.b_has_colors = b_has_colors;
        self.b_has_tangent_basis = b_has_tangent_basis;
        self.vertices
            .resize_with(num_vertices, FNiagaraDynamicMeshVertex::default);
        for v in &mut self.vertices {
            v.tex_coords.resize(num_tex_coords, [0.0, 0.0]);
        }
    }

    /// Set the number of mesh sections, allocating or truncating triangle lists.
    pub fn set_section_count(&mut self, count: usize) {
        self.sections
            .resize(count, FNiagaraDynamicMeshSection::default());
        self.section_triangles.resize_with(count, Vec::new);
    }

    /// Configure section metadata and allocate exact triangle count.
    pub fn set_section_data(
        &mut self,
        section_index: usize,
        num_triangles: i32,
        material_index: i32,
    ) -> bool {
        let Some(sec) = self.sections.get_mut(section_index) else {
            return false;
        };
        let n = num_triangles.max(0);
        sec.num_triangles = n;
        sec.material_index = material_index;
        self.section_triangles[section_index].resize(n as usize, [0, 0, 0]);
        true
    }

    /// Clear triangles across all sections.
    pub fn clear_all_section_triangles(&mut self) {
        for (sec, tris) in self
            .sections
            .iter_mut()
            .zip(self.section_triangles.iter_mut())
        {
            sec.num_triangles = 0;
            tris.clear();
        }
    }

    /// Clear triangles of one section.
    pub fn clear_section_triangles(&mut self, section_index: usize) -> bool {
        if let Some(sec) = self.sections.get_mut(section_index) {
            sec.num_triangles = 0;
            self.section_triangles[section_index].clear();
            true
        } else {
            false
        }
    }

    /// Append `count` triangles to `section_index`, returning the first allocated triangle index.
    pub fn allocate_section_triangles(
        &mut self,
        section_index: usize,
        count: usize,
    ) -> Option<usize> {
        let sec = self.sections.get_mut(section_index)?;
        let tris = self.section_triangles.get_mut(section_index)?;
        let start = tris.len();
        tris.resize(start + count, [0, 0, 0]);
        sec.num_triangles = tris.len() as i32;
        Some(start)
    }

    /// Append one triangle `(v0, v1, v2)` to `section_index` and return its triangle index.
    pub fn append_triangle(&mut self, section_index: usize, indices: [u32; 3]) -> Option<usize> {
        let sec = self.sections.get_mut(section_index)?;
        let tris = self.section_triangles.get_mut(section_index)?;
        let idx = tris.len();
        tris.push(indices);
        sec.num_triangles = tris.len() as i32;
        Some(idx)
    }

    /// Set the vertex indices of triangle `tri_index` in `section_index`.
    pub fn set_triangle_vertices(
        &mut self,
        section_index: usize,
        tri_index: usize,
        indices: [u32; 3],
    ) -> bool {
        let Some(tri) = self
            .section_triangles
            .get_mut(section_index)
            .and_then(|t| t.get_mut(tri_index))
        else {
            return false;
        };
        *tri = indices;
        true
    }

    /// Read the vertex indices of triangle `tri_index` in `section_index`.
    pub fn get_triangle_vertices(
        &self,
        section_index: usize,
        tri_index: usize,
    ) -> Option<[u32; 3]> {
        self.section_triangles
            .get(section_index)
            .and_then(|t| t.get(tri_index))
            .copied()
    }

    /// Set vertex position by index.
    pub fn set_vertex_position(&mut self, vertex_index: usize, pos: [f32; 3]) -> bool {
        let Some(v) = self.vertices.get_mut(vertex_index) else {
            return false;
        };
        v.position = pos;
        true
    }

    /// Set vertex color by index when colors are enabled.
    pub fn set_vertex_color(&mut self, vertex_index: usize, color: [f32; 4]) -> bool {
        if !self.b_has_colors {
            return false;
        }
        let Some(v) = self.vertices.get_mut(vertex_index) else {
            return false;
        };
        v.color = color;
        true
    }

    /// Set vertex UV coordinate for `uv_channel`.
    pub fn set_vertex_tex_coord(
        &mut self,
        vertex_index: usize,
        uv_channel: usize,
        uv: [f32; 2],
    ) -> bool {
        let Some(slot) = self
            .vertices
            .get_mut(vertex_index)
            .and_then(|v| v.tex_coords.get_mut(uv_channel))
        else {
            return false;
        };
        *slot = uv;
        true
    }

    /// Recompute `local_bounds` from all current vertex positions.
    pub fn recompute_local_bounds(&mut self) {
        if self.vertices.is_empty() {
            return;
        }
        let mut bmin = [f32::MAX; 3];
        let mut bmax = [f32::MIN; 3];
        for v in &self.vertices {
            for a in 0..3 {
                bmin[a] = bmin[a].min(v.position[a]);
                bmax[a] = bmax[a].max(v.position[a]);
            }
        }
        self.local_bounds = FDynamicMeshBounds {
            min: bmin,
            max: bmax,
        };
    }

    /// Compare two mesh snapshots within `tolerance` matching `SimCacheCompareFrame`.
    pub fn compare_within_tolerance(&self, other: &Self, tolerance: f32) -> Result<(), String> {
        if self.sections != other.sections
            || self.section_triangles != other.section_triangles
            || self.vertices.len() != other.vertices.len()
        {
            return Err("DynamicMesh topology mismatch".to_string());
        }
        for (idx, (a, b)) in self.vertices.iter().zip(other.vertices.iter()).enumerate() {
            for axis in 0..3 {
                if (a.position[axis] - b.position[axis]).abs() > tolerance {
                    return Err(format!("Vertex {idx} position delta exceeded {tolerance}"));
                }
            }
        }
        Ok(())
    }
}

/// Niagara Data Interface building procedural renderable meshes at runtime (`UNiagaraDataInterfaceDynamicMesh`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceDynamicMesh {
    pub sections: Vec<FNiagaraDynamicMeshSection>,
    pub material_paths: Vec<String>,
    pub num_vertices: i32,
    pub num_tex_coords: i32,
    pub b_has_colors: bool,
    pub b_has_tangent_basis: bool,
    pub b_clear_triangles_per_frame: bool,
    pub default_bounds: FDynamicMeshBounds,
}

impl UNiagaraDataInterfaceDynamicMesh {
    /// Allocate and initialize per-instance dynamic mesh storage.
    pub fn init_per_instance_data(&self) -> FNDIDynamicMeshInstanceData {
        let mut inst = FNDIDynamicMeshInstanceData {
            local_bounds: self.default_bounds,
            ..Default::default()
        };
        inst.set_mesh_properties(
            self.num_vertices.max(0) as usize,
            self.num_tex_coords.max(0) as usize,
            self.b_has_colors,
            self.b_has_tangent_basis,
        );
        inst.set_section_count(self.sections.len());
        for (i, sec) in self.sections.iter().enumerate() {
            inst.set_section_data(i, sec.num_triangles, sec.material_index);
        }
        inst
    }

    /// Execute per-frame pre-simulate tick, clearing triangles when `b_clear_triangles_per_frame` is set.
    pub fn per_instance_tick(&self, inst: &mut FNDIDynamicMeshInstanceData) {
        if self.b_clear_triangles_per_frame {
            inst.clear_all_section_triangles();
        }
    }
}

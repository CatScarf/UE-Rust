use crate::index_util::{FIndex2i, FIndex3i, INVALID_ID, find_edge_index_in_tri};
use crate::small_list_set::FSmallListSet;

/// Optional mesh component bitmask matching UE 6 EMeshComponents.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMeshComponents {
    #[default]
    None = 0,
    VertexNormals = 1,
    VertexColors = 2,
    VertexUVs = 4,
    FaceGroups = 8,
    All = 15,
}

/// Topological edge connecting two ordered vertices and up to two incident triangles matching UE 6 FDynamicMesh3::FEdge.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FDynamicMeshEdge {
    pub vert: FIndex2i,
    pub tri: FIndex2i,
}

/// Indexed manifold-capable dynamic triangle mesh matching UE 6 FDynamicMesh3.
#[derive(Debug, Clone)]
pub struct FDynamicMesh3 {
    pub vertices: Vec<[f64; 3]>,
    pub vertex_valid: Vec<bool>,
    pub vertex_count: usize,
    pub vertex_normals: Option<Vec<[f32; 3]>>,
    pub vertex_colors: Option<Vec<[f32; 3]>>,
    pub vertex_uvs: Option<Vec<[f32; 2]>>,
    pub vertex_edge_lists: FSmallListSet,
    pub triangles: Vec<FIndex3i>,
    pub triangle_valid: Vec<bool>,
    pub triangle_count: usize,
    pub triangle_edges: Vec<FIndex3i>,
    pub triangle_groups: Option<Vec<i32>>,
    pub edges: Vec<FDynamicMeshEdge>,
    pub edge_valid: Vec<bool>,
    pub edge_count: usize,
    pub group_id_counter: i32,
    pub shape_timestamp: u64,
    pub topology_timestamp: u64,
}

impl Default for FDynamicMesh3 {
    /// Construct an empty FDynamicMesh3 without optional vertex buffers.
    fn default() -> Self {
        Self {
            vertices: Vec::new(),
            vertex_valid: Vec::new(),
            vertex_count: 0,
            vertex_normals: None,
            vertex_colors: None,
            vertex_uvs: None,
            vertex_edge_lists: FSmallListSet::new(),
            triangles: Vec::new(),
            triangle_valid: Vec::new(),
            triangle_count: 0,
            triangle_edges: Vec::new(),
            triangle_groups: None,
            edges: Vec::new(),
            edge_valid: Vec::new(),
            edge_count: 0,
            group_id_counter: 0,
            shape_timestamp: 1,
            topology_timestamp: 1,
        }
    }
}

impl FDynamicMesh3 {
    pub const INVALID_ID: i32 = INVALID_ID;
    pub const NON_MANIFOLD_ID: i32 = -2;
    pub const DUPLICATE_TRIANGLE_ID: i32 = -3;

    /// Construct a mesh with optional per-vertex normals, colors, UVs, and triangle groups enabled.
    pub fn with_components(normals: bool, colors: bool, uvs: bool, face_groups: bool) -> Self {
        Self {
            vertex_normals: normals.then(Vec::new),
            vertex_colors: colors.then(Vec::new),
            vertex_uvs: uvs.then(Vec::new),
            triangle_groups: face_groups.then(Vec::new),
            ..Self::default()
        }
    }

    /// Return the upper bound (exclusive) on vertex IDs.
    pub fn max_vertex_id(&self) -> i32 {
        self.vertices.len() as i32
    }

    /// Return the upper bound (exclusive) on triangle IDs.
    pub fn max_triangle_id(&self) -> i32 {
        self.triangles.len() as i32
    }

    /// Return the upper bound (exclusive) on edge IDs.
    pub fn max_edge_id(&self) -> i32 {
        self.edges.len() as i32
    }

    /// Return true when `vid` refers to a live vertex.
    pub fn is_vertex(&self, vid: i32) -> bool {
        vid >= 0
            && self
                .vertex_valid
                .get(vid as usize)
                .copied()
                .unwrap_or(false)
    }

    /// Return true when `tid` refers to a live triangle.
    pub fn is_triangle(&self, tid: i32) -> bool {
        tid >= 0
            && self
                .triangle_valid
                .get(tid as usize)
                .copied()
                .unwrap_or(false)
    }

    /// Return true when `eid` refers to a live edge.
    pub fn is_edge(&self, eid: i32) -> bool {
        eid >= 0 && self.edge_valid.get(eid as usize).copied().unwrap_or(false)
    }

    /// Return true when no holes exist in vertex, triangle, or edge index spaces.
    pub fn is_compact(&self) -> bool {
        self.vertex_count == self.vertices.len()
            && self.triangle_count == self.triangles.len()
            && self.edge_count == self.edges.len()
    }

    /// Allocate a new unique triangle group identifier.
    pub fn allocate_triangle_group(&mut self) -> i32 {
        let g = self.group_id_counter;
        self.group_id_counter += 1;
        g
    }

    /// Enable per-triangle face groups if not already enabled.
    pub fn enable_triangle_groups(&mut self, initial_group: i32) {
        if self.triangle_groups.is_none() {
            self.triangle_groups = Some(vec![initial_group; self.triangles.len()]);
        }
    }

    /// Enable per-vertex normals buffer if not already enabled.
    pub fn enable_vertex_normals(&mut self, default_normal: [f32; 3]) {
        if self.vertex_normals.is_none() {
            self.vertex_normals = Some(vec![default_normal; self.vertices.len()]);
        }
    }

    /// Append a new vertex at `position` and return its vertex ID.
    pub fn append_vertex(&mut self, position: [f64; 3]) -> i32 {
        let vid = self.vertices.len() as i32;
        self.vertices.push(position);
        self.vertex_valid.push(true);
        self.vertex_count += 1;
        self.vertex_edge_lists.allocate_at(vid as usize);
        if let Some(n) = &mut self.vertex_normals {
            n.push([0.0, 0.0, 1.0]);
        }
        if let Some(c) = &mut self.vertex_colors {
            c.push([1.0, 1.0, 1.0]);
        }
        if let Some(uv) = &mut self.vertex_uvs {
            uv.push([0.0, 0.0]);
        }
        self.shape_timestamp += 1;
        self.topology_timestamp += 1;
        vid
    }

    /// Return the 3D position of vertex `vid`, or `[0, 0, 0]` if invalid.
    pub fn get_vertex(&self, vid: i32) -> [f64; 3] {
        if self.is_vertex(vid) {
            self.vertices[vid as usize]
        } else {
            [0.0; 3]
        }
    }

    /// Update the 3D position of live vertex `vid`.
    pub fn set_vertex(&mut self, vid: i32, pos: [f64; 3]) {
        if self.is_vertex(vid) {
            self.vertices[vid as usize] = pos;
            self.shape_timestamp += 1;
        }
    }

    /// Find the edge ID connecting `va` and `vb`, or `INVALID_ID`.
    pub fn find_edge(&self, va: i32, vb: i32) -> i32 {
        if !self.is_vertex(va) || !self.is_vertex(vb) {
            return Self::INVALID_ID;
        }
        let target = FIndex2i::new(va, vb).sorted();
        for eid in self.vertex_edge_lists.values(va as usize) {
            if self.is_edge(eid) && self.edges[eid as usize].vert == target {
                return eid;
            }
        }
        Self::INVALID_ID
    }

    /// Append triangle `(a, b, c)` with group `gid`, creating or linking manifold edges.
    pub fn append_triangle(&mut self, tri: FIndex3i, gid: i32) -> i32 {
        if !self.is_vertex(tri.a) || !self.is_vertex(tri.b) || !self.is_vertex(tri.c) {
            return Self::INVALID_ID;
        }
        if tri.a == tri.b || tri.b == tri.c || tri.c == tri.a {
            return Self::INVALID_ID;
        }
        let e0 = self.find_edge(tri.a, tri.b);
        let e1 = self.find_edge(tri.b, tri.c);
        let e2 = self.find_edge(tri.c, tri.a);
        for eid in [e0, e1, e2] {
            if eid != Self::INVALID_ID && self.edges[eid as usize].tri.b != Self::INVALID_ID {
                return Self::NON_MANIFOLD_ID;
            }
        }
        if e0 != Self::INVALID_ID && e1 != Self::INVALID_ID && e2 != Self::INVALID_ID {
            let t0 = self.edges[e0 as usize].tri.a;
            if t0 != Self::INVALID_ID && self.triangles[t0 as usize].contains(tri.c) {
                return Self::DUPLICATE_TRIANGLE_ID;
            }
        }
        let tid = self.triangles.len() as i32;
        self.triangles.push(tri);
        self.triangle_valid.push(true);
        self.triangle_count += 1;
        if let Some(groups) = &mut self.triangle_groups {
            groups.push(gid);
        }
        let edge0 = self.add_or_attach_edge(tri.a, tri.b, tid, e0);
        let edge1 = self.add_or_attach_edge(tri.b, tri.c, tid, e1);
        let edge2 = self.add_or_attach_edge(tri.c, tri.a, tid, e2);
        self.triangle_edges.push(FIndex3i::new(edge0, edge1, edge2));
        self.topology_timestamp += 1;
        tid
    }

    /// Return the vertex triple of triangle `tid`.
    pub fn get_triangle(&self, tid: i32) -> FIndex3i {
        if self.is_triangle(tid) {
            self.triangles[tid as usize]
        } else {
            FIndex3i::invalid()
        }
    }

    /// Return the edge triple of triangle `tid`.
    pub fn get_tri_edges(&self, tid: i32) -> FIndex3i {
        if self.is_triangle(tid) {
            self.triangle_edges[tid as usize]
        } else {
            FIndex3i::invalid()
        }
    }

    /// Remove triangle `tid` and detach/delete orphaned edges.
    pub fn remove_triangle(&mut self, tid: i32, remove_isolated_verts: bool) -> bool {
        if !self.is_triangle(tid) {
            return false;
        }
        let tri = self.triangles[tid as usize];
        let te = self.triangle_edges[tid as usize];
        self.triangle_valid[tid as usize] = false;
        self.triangle_count -= 1;
        for eid in [te.a, te.b, te.c] {
            self.detach_triangle_from_edge(eid, tid);
        }
        if remove_isolated_verts {
            for vid in [tri.a, tri.b, tri.c] {
                if self.is_vertex(vid) && self.vertex_edge_lists.get_count(vid as usize) == 0 {
                    self.vertex_valid[vid as usize] = false;
                    self.vertex_count -= 1;
                }
            }
        }
        self.topology_timestamp += 1;
        true
    }

    /// Find the local edge index `0..=2` inside `tid` connecting `va` and `vb`.
    pub fn find_edge_index_in_tri(&self, tid: i32, va: i32, vb: i32) -> i32 {
        if !self.is_triangle(tid) {
            return Self::INVALID_ID;
        }
        find_edge_index_in_tri(va, vb, self.triangles[tid as usize])
    }

    /// Create a new edge or attach `tid` as the second incident triangle on `existing_eid`.
    fn add_or_attach_edge(&mut self, va: i32, vb: i32, tid: i32, existing_eid: i32) -> i32 {
        if existing_eid != Self::INVALID_ID {
            self.edges[existing_eid as usize].tri.b = tid;
            return existing_eid;
        }
        let vert = FIndex2i::new(va, vb).sorted();
        let eid = self.edges.len() as i32;
        self.edges.push(FDynamicMeshEdge {
            vert,
            tri: FIndex2i::new(tid, Self::INVALID_ID),
        });
        self.edge_valid.push(true);
        self.edge_count += 1;
        self.vertex_edge_lists.insert(vert.a as usize, eid);
        self.vertex_edge_lists.insert(vert.b as usize, eid);
        eid
    }

    /// Detach `tid` from `eid`, deleting `eid` if no incident triangles remain.
    fn detach_triangle_from_edge(&mut self, eid: i32, tid: i32) {
        if !self.is_edge(eid) {
            return;
        }
        let e = &mut self.edges[eid as usize];
        if e.tri.a == tid {
            e.tri.a = e.tri.b;
            e.tri.b = Self::INVALID_ID;
        } else if e.tri.b == tid {
            e.tri.b = Self::INVALID_ID;
        }
        if e.tri.a == Self::INVALID_ID {
            let va = e.vert.a as usize;
            let vb = e.vert.b as usize;
            self.edge_valid[eid as usize] = false;
            self.edge_count -= 1;
            self.vertex_edge_lists.remove(va, eid);
            self.vertex_edge_lists.remove(vb, eid);
        }
    }
}

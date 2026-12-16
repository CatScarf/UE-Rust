use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;

/// Kind of point set adapted from an FDynamicMesh3 matching UE 6 MeshAdapterUtil.cpp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EPointSetAdapterKind {
    Vertices,
    TriangleCentroids,
    EdgeMidpoints,
    BoundaryEdgeMidpoints,
}

/// Lightweight read-only point-set view over a mesh matching UE 6 FPointSetAdapterd.
pub struct FPointSetAdapterd<'a> {
    pub mesh: &'a FDynamicMesh3,
    pub kind: EPointSetAdapterKind,
}

impl<'a> FPointSetAdapterd<'a> {
    /// Return the exclusive upper bound on point IDs.
    pub fn max_point_id(&self) -> i32 {
        match self.kind {
            EPointSetAdapterKind::Vertices => self.mesh.max_vertex_id(),
            EPointSetAdapterKind::TriangleCentroids => self.mesh.max_triangle_id(),
            EPointSetAdapterKind::EdgeMidpoints | EPointSetAdapterKind::BoundaryEdgeMidpoints => {
                self.mesh.max_edge_id()
            }
        }
    }

    /// Return the count of valid points in the adapted set.
    pub fn point_count(&self) -> usize {
        match self.kind {
            EPointSetAdapterKind::Vertices => self.mesh.vertex_count,
            EPointSetAdapterKind::TriangleCentroids => self.mesh.triangle_count,
            EPointSetAdapterKind::EdgeMidpoints => self.mesh.edge_count,
            EPointSetAdapterKind::BoundaryEdgeMidpoints => (0..self.mesh.max_edge_id())
                .filter(|&eid| FDynamicMeshQueries::is_boundary_edge(self.mesh, eid))
                .count(),
        }
    }

    /// Return true when `id` refers to a valid point in the adapted set.
    pub fn is_point(&self, id: i32) -> bool {
        match self.kind {
            EPointSetAdapterKind::Vertices => self.mesh.is_vertex(id),
            EPointSetAdapterKind::TriangleCentroids => self.mesh.is_triangle(id),
            EPointSetAdapterKind::EdgeMidpoints => self.mesh.is_edge(id),
            EPointSetAdapterKind::BoundaryEdgeMidpoints => {
                FDynamicMeshQueries::is_boundary_edge(self.mesh, id)
            }
        }
    }

    /// Return the 3D position of point `id`.
    pub fn get_point(&self, id: i32) -> [f64; 3] {
        match self.kind {
            EPointSetAdapterKind::Vertices => self.mesh.get_vertex(id),
            EPointSetAdapterKind::TriangleCentroids => {
                FDynamicMeshQueries::get_tri_centroid(self.mesh, id)
            }
            EPointSetAdapterKind::EdgeMidpoints | EPointSetAdapterKind::BoundaryEdgeMidpoints => {
                if !self.mesh.is_edge(id) {
                    return [0.0; 3];
                }
                let e = self.mesh.edges[id as usize];
                FMathd::lerp3(
                    self.mesh.get_vertex(e.vert.a),
                    self.mesh.get_vertex(e.vert.b),
                    0.5,
                )
            }
        }
    }

    /// Return true when per-point normals are available.
    pub fn has_normals(&self) -> bool {
        match self.kind {
            EPointSetAdapterKind::Vertices => self.mesh.vertex_normals.is_some(),
            EPointSetAdapterKind::TriangleCentroids => true,
            EPointSetAdapterKind::EdgeMidpoints | EPointSetAdapterKind::BoundaryEdgeMidpoints => {
                false
            }
        }
    }

    /// Return the normal associated with point `id`.
    pub fn get_point_normal(&self, id: i32) -> [f32; 3] {
        match self.kind {
            EPointSetAdapterKind::Vertices => self
                .mesh
                .vertex_normals
                .as_ref()
                .and_then(|n| n.get(id as usize).copied())
                .unwrap_or([0.0, 0.0, 1.0]),
            EPointSetAdapterKind::TriangleCentroids => {
                let n = FDynamicMeshQueries::get_tri_normal(self.mesh, id);
                [n[0] as f32, n[1] as f32, n[2] as f32]
            }
            EPointSetAdapterKind::EdgeMidpoints | EPointSetAdapterKind::BoundaryEdgeMidpoints => {
                [0.0, 1.0, 0.0]
            }
        }
    }
}

/// Read-only triangle mesh adapter with optional affine vertex transform matching UE 6 FTriangleMeshAdapterd.
pub struct FTriangleMeshAdapterd<'a> {
    pub mesh: &'a FDynamicMesh3,
    pub translation: [f64; 3],
    pub scale: [f64; 3],
}

impl<'a> FTriangleMeshAdapterd<'a> {
    /// Return true when `tid` is a live triangle.
    pub fn is_triangle(&self, tid: i32) -> bool {
        self.mesh.is_triangle(tid)
    }

    /// Return true when `vid` is a live vertex.
    pub fn is_vertex(&self, vid: i32) -> bool {
        self.mesh.is_vertex(vid)
    }

    /// Return the triangle vertex triple for `tid`.
    pub fn get_triangle(&self, tid: i32) -> FIndex3i {
        self.mesh.get_triangle(tid)
    }

    /// Return the transformed 3D position of vertex `vid`.
    pub fn get_vertex(&self, vid: i32) -> [f64; 3] {
        let p = self.mesh.get_vertex(vid);
        [
            p[0] * self.scale[0] + self.translation[0],
            p[1] * self.scale[1] + self.translation[1],
            p[2] * self.scale[2] + self.translation[2],
        ]
    }
}

/// Build a vertex point-set adapter over `mesh`.
pub fn make_vertices_adapter(mesh: &FDynamicMesh3) -> FPointSetAdapterd<'_> {
    FPointSetAdapterd {
        mesh,
        kind: EPointSetAdapterKind::Vertices,
    }
}

/// Build a triangle-centroid point-set adapter over `mesh`.
pub fn make_tri_centroids_adapter(mesh: &FDynamicMesh3) -> FPointSetAdapterd<'_> {
    FPointSetAdapterd {
        mesh,
        kind: EPointSetAdapterKind::TriangleCentroids,
    }
}

/// Build an edge-midpoint point-set adapter over `mesh`.
pub fn make_edge_midpoints_adapter(mesh: &FDynamicMesh3) -> FPointSetAdapterd<'_> {
    FPointSetAdapterd {
        mesh,
        kind: EPointSetAdapterKind::EdgeMidpoints,
    }
}

/// Build a boundary-edge-midpoint point-set adapter over `mesh`.
pub fn make_boundary_edge_midpoints_adapter(mesh: &FDynamicMesh3) -> FPointSetAdapterd<'_> {
    FPointSetAdapterd {
        mesh,
        kind: EPointSetAdapterKind::BoundaryEdgeMidpoints,
    }
}

/// Build an identity triangle-mesh adapter over `mesh`.
pub fn make_dynamic_mesh_adapter(mesh: &FDynamicMesh3) -> FTriangleMeshAdapterd<'_> {
    FTriangleMeshAdapterd {
        mesh,
        translation: [0.0; 3],
        scale: [1.0; 3],
    }
}

/// Build a translated/scaled triangle-mesh adapter over `mesh`.
pub fn make_transformed_dynamic_mesh_adapter(
    mesh: &FDynamicMesh3,
    translation: [f64; 3],
    scale: [f64; 3],
) -> FTriangleMeshAdapterd<'_> {
    FTriangleMeshAdapterd {
        mesh,
        translation,
        scale,
    }
}

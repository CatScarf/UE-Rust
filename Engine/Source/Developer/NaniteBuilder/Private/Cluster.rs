use hashbrown::HashMap;
pub use mesh_simplifier::{FMesh, FTriangle, FVertex, FVertexIndex};
use mesh_simplifier::{FMeshSimplifier, FReductionTarget, FSettings};
use std::array::from_fn;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct FVertexFormat {
    pub tangents: bool,
    pub colors: bool,
    pub tex_coords: u8,
    pub bone_influences: u8,
    pub cloth_triangle: bool,
}

impl FVertexFormat {
    /// Locate the first UV pair after the normal, tangent and color.
    pub fn uv_offset(self) -> usize {
        3 + 4 * usize::from(self.tangents) + 4 * usize::from(self.colors)
    }

    /// Count all scalar channels following the position.
    pub fn attributes(self) -> usize {
        self.uv_offset()
            + 2 * usize::from(self.tex_coords)
            + 2 * usize::from(self.bone_influences)
            + usize::from(self.cloth_triangle)
    }

    /// Normalize an interpolated direction without replacing a zero-length vector.
    fn normalize(v: &mut [f32]) {
        let size = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
        if size > 1e-8 {
            let reciprocal = size.sqrt().recip();
            for value in v {
                *value *= reciprocal;
            }
        }
    }

    /// Restore an orthogonal tangent frame and clamp interpolated vertex colors.
    pub fn correct(self, v: &mut [f32]) {
        Self::normalize(&mut v[..3]);
        if self.tangents {
            let projection = v[0] * v[3] + v[1] * v[4] + v[2] * v[5];
            for i in 0..3 {
                v[i + 3] -= projection * v[i];
            }
            Self::normalize(&mut v[3..6]);
            v[6] = if v[6] < 0. { -1. } else { 1. };
        }
        if self.colors {
            let offset = self.uv_offset();
            for c in &mut v[offset - 4..offset] {
                *c = c.clamp(0., 1.);
            }
        }
    }

    /// Derive channel error scales from per-triangle texture area.
    fn weights(self, areas: &[f32], count: f32, lerp: bool) -> Vec<f32> {
        let mut weights = vec![1.; 3];
        if self.tangents {
            weights.extend([0.0625, 0.0625, 0.0625, 0.5]);
        }
        if self.colors {
            weights.extend([0.0625; 4]);
        }
        for &area in areas {
            let size = (area / count).sqrt().max(1. / 1024.);
            let w = if lerp { 1. / (128. * size) } else { 0. };
            weights.extend([w, w]);
        }
        weights.resize(self.attributes(), 0.);
        weights
    }

    /// Preserve coincident skin and cloth payloads by copying the nearest endpoint.
    fn position_attributes(self) -> Vec<std::ops::Range<usize>> {
        let start = self.uv_offset() + 2 * usize::from(self.tex_coords);
        let end = start + 2 * usize::from(self.bone_influences);
        let mut ranges = Vec::new();
        if end != start {
            ranges.push(start..end);
        }
        if self.cloth_triangle {
            ranges.push(end..end + 1);
        }
        ranges
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FClusterSettings {
    pub lerp_uvs: bool,
    pub max_edge_length_factor: f32,
    pub vertex_degree_cutoff: u32,
}

#[derive(Debug)]
pub struct FCluster {
    pub mesh: FMesh,
    pub format: FVertexFormat,
    pub external_edges: Vec<u8>,
    pub bounds: [[f32; 3]; 2],
    pub surface_area: f32,
}

type Edge = [[u32; 3]; 2];

/// Make the lookup key sensitive to winding and insensitive to signed zero.
fn edge_key(points: [[f32; 3]; 2]) -> Edge {
    points.map(|p| p.map(|v| if v == 0. { 0 } else { v.to_bits() }))
}

/// Return the endpoints of a directed cluster edge.
fn endpoints(mesh: &FMesh, i: usize) -> [[f32; 3]; 2] {
    let ids = mesh.triangles[i / 3].vertices;
    from_fn(|step| mesh.vertices[ids[(i + step) % 3].0 as usize].position)
}

/// Extend each axis separately so the cluster retains its earlier bounds.
fn include(bounds: &mut [[f32; 3]; 2], point: [f32; 3]) {
    for (axis, v) in point.into_iter().enumerate() {
        bounds[0][axis] = bounds[0][axis].min(v);
        bounds[1][axis] = bounds[1][axis].max(v);
    }
}

impl FCluster {
    /// Validate the complete vertex record before deriving leaf surface area and bounds.
    pub fn new(
        mesh: FMesh,
        format: FVertexFormat,
        external_edges: Vec<u8>,
    ) -> Result<Self, String> {
        if format.tex_coords > 8
            || mesh.triangles.is_empty()
            || external_edges.len() != mesh.triangles.len() * 3
        {
            return Err("Invalid cluster triangle, UV or external edge count".into());
        }
        mesh.validate(format.attributes())
            .map_err(|e| format!("Initialize triangle cluster: {e}"))?;
        let mut bounds = [[f32::MAX; 3], [-f32::MAX; 3]];
        for v in &mesh.vertices {
            include(&mut bounds, v.position);
        }
        let mut surface_area = 0.;
        for face in &mesh.triangles {
            let [a, b, c] = face.vertices.map(|i| mesh.vertices[i.0 as usize].position);
            let u: [f32; 3] = from_fn(|i| b[i] - a[i]);
            let v: [f32; 3] = from_fn(|i| c[i] - a[i]);
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            surface_area += 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        }
        Ok(Self {
            mesh,
            format,
            external_edges,
            bounds,
            surface_area,
        })
    }

    /// Tag mirrored UV islands in the high material bits for the duration of reduction.
    fn mark_uv_seams(&mut self) -> Vec<f32> {
        let mut areas = vec![0.; usize::from(self.format.tex_coords)];
        let base = self.format.uv_offset();
        for t in &mut self.mesh.triangles {
            let [a, b, c] = t
                .vertices
                .map(|v| &self.mesh.vertices[v.0 as usize].attributes);
            for (i, total) in areas.iter_mut().enumerate() {
                let u = base + 2 * i;
                let v = u + 1;
                let signed = 0.5 * ((b[u] - a[u]) * (c[v] - a[v]) - (b[v] - a[v]) * (c[u] - a[u]));
                *total += signed.abs();
                t.material |= u32::from(signed >= 0.) << (24 + i);
            }
        }
        areas
    }

    /// Shift the typical triangle size to the exponent of one quarter.
    fn position_scale(&self) -> f32 {
        let size = (self.surface_area / self.mesh.triangles.len() as f32)
            .sqrt()
            .max(0.00002);
        let exponent = (125 - ((size.to_bits() >> 23) & 255) as i32).clamp(-126, 127);
        f32::from_bits(((exponent + 127) as u32) << 23)
    }

    /// Reduce a cluster while retaining directed boundary multiplicities and material assignments.
    pub fn simplify_triangles(
        mut self,
        settings: FClusterSettings,
        goal: u32,
        error: f32,
        limit: u32,
    ) -> Result<(Self, f32), String> {
        let count = self.mesh.triangles.len() as u32;
        if (goal >= count && error == 0.) || limit >= count {
            return Ok((self, 0.));
        }
        if limit > goal || !error.is_finite() || error < 0. {
            return Err("Invalid cluster reduction limits".into());
        }
        let areas = self.mark_uv_seams();
        let scale = self.position_scale();
        let format = self.format;
        let weights = format.weights(&areas, count as f32, settings.lerp_uvs);
        let ranges = format.position_attributes();
        let mut policy = FSettings::new(&weights);
        policy.max_edge_length_factor = settings.max_edge_length_factor;
        policy.degree_cutoff = settings.vertex_degree_cutoff;
        policy.position_attributes = &ranges;
        for v in &mut self.mesh.vertices {
            v.position = v.position.map(|c| c * scale);
        }
        let target = FReductionTarget {
            vertices: self.mesh.vertices.len() as u32,
            triangles: goal,
            error_squared: (error * scale) * (error * scale),
            min_vertices: 0,
            min_triangles: limit,
            max_error_squared: f32::MAX,
        };
        let mut locks = HashMap::new();
        for (i, &n) in self.external_edges.iter().enumerate() {
            if n != 0 {
                locks.insert(edge_key(endpoints(&self.mesh, i)), n);
            }
        }
        let mut reducer = FMeshSimplifier::new(self.mesh, policy)
            .map_err(|e| format!("Build cluster reduction topology: {e}"))?;
        for edge in locks.keys() {
            for &p in edge {
                reducer.lock_position(p.map(f32::from_bits));
            }
        }
        let (mut mesh, cost) = reducer
            .simplify(target, |v| format.correct(v))
            .map_err(|e| format!("Collapse cluster edges: {e}"))?;
        if mesh.triangles.is_empty() {
            return Err("Cluster has no surviving source triangle".into());
        }
        self.external_edges = (0..mesh.triangles.len() * 3)
            .map(|i| {
                locks
                    .get(&edge_key(endpoints(&mesh, i)))
                    .copied()
                    .unwrap_or(0)
            })
            .collect();
        let inverse = scale.recip();
        for v in &mut mesh.vertices {
            v.position = v.position.map(|c| c * inverse);
            include(&mut self.bounds, v.position);
        }
        for face in &mut mesh.triangles {
            face.material &= 0x00ffffff;
        }
        self.mesh = mesh;
        Ok((self, cost.sqrt() * inverse))
    }
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FTriangleIndex(pub u32);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FEdgeIndex(pub u32);

pub struct FAdjacency {
    links: Vec<smallvec::SmallVec<[FEdgeIndex; 1]>>,
}

impl FAdjacency {
    /// Visit every oppositely wound coincident edge, including non-manifold neighbors.
    pub fn neighbors(&self, edge: FEdgeIndex) -> &[FEdgeIndex] {
        &self.links[edge.0 as usize]
    }
}

impl FVertexFormat {
    /// Combine all channels required by a group of triangle clusters.
    fn union(self, other: Self) -> Self {
        Self {
            tangents: self.tangents || other.tangents,
            colors: self.colors || other.colors,
            tex_coords: self.tex_coords.max(other.tex_coords),
            bone_influences: self.bone_influences.max(other.bone_influences),
            cloth_triangle: self.cloth_triangle || other.cloth_triangle,
        }
    }

    /// Expand a vertex into the group layout before searching for identical wedges.
    fn copy_attributes(self, src: Self, vertex: &FVertex) -> FVertex {
        if self == src {
            return vertex.clone();
        }
        let values = &vertex.attributes;
        let mut out = FVertex {
            position: vertex.position,
            attributes: Default::default(),
        };
        let a = &mut out.attributes;
        a.resize(self.attributes(), 0.);
        a[..3].copy_from_slice(&values[..3]);
        if self.tangents {
            if src.tangents {
                a[3..7].copy_from_slice(&values[3..7]);
            } else {
                a[6] = 1.;
            }
        }
        let from = src.uv_offset();
        let to = self.uv_offset();
        if self.colors {
            if src.colors {
                a[to - 4..to].copy_from_slice(&values[from - 4..from]);
            } else {
                a[to - 4..to].fill(1.);
            }
        }
        let uv = 2 * usize::from(src.tex_coords);
        a[to..to + uv].copy_from_slice(&values[from..from + uv]);
        let skin = 2 * usize::from(src.bone_influences);
        let target = to + 2 * usize::from(self.tex_coords);
        a[target..target + skin].copy_from_slice(&values[from + uv..from + uv + skin]);
        if src.cloth_triangle {
            a[self.attributes() - 1] = values[src.attributes() - 1];
        }
        out
    }
}

impl FCluster {
    /// Match reversed endpoints by position even where normals and UVs split.
    pub fn build_adjacency(&self) -> FAdjacency {
        let count = self.mesh.triangles.len() * 3;
        let mut chains: HashMap<Edge, smallvec::SmallVec<[FEdgeIndex; 1]>> =
            HashMap::with_capacity(count);
        let mut links = vec![smallvec::SmallVec::new(); count];
        for i in 0..count {
            let edge = edge_key(endpoints(&self.mesh, i));
            let id = FEdgeIndex(i as u32);
            if let Some(chain) = chains.get(&[edge[1], edge[0]]) {
                for &other in chain.iter().rev() {
                    links[i].push(other);
                    links[other.0 as usize].push(id);
                }
            }
            chains.entry(edge).or_default().push(id);
        }
        FAdjacency { links }
    }

    /// Split a triangle permutation into local vertex arrays and count newly exposed seams.
    pub fn split(&self, groups: &[Vec<FTriangleIndex>]) -> Result<Vec<Self>, String> {
        let mut owners = vec![None; self.mesh.triangles.len()];
        for (group, indices) in groups.iter().enumerate() {
            if indices.is_empty() || indices.len() > 128 {
                return Err(format!("Invalid size of cluster {group}"));
            }
            for &id in indices {
                let slot = owners
                    .get_mut(id.0 as usize)
                    .ok_or_else(|| format!("Unknown triangle {id:?}"))?;
                if slot.replace(group).is_some() {
                    return Err(format!("Overlapping partition at {id:?}"));
                }
            }
        }
        if owners.contains(&None) {
            return Err("Incomplete triangle partition".into());
        }
        let adjacency = self.build_adjacency();
        let mut result = Vec::with_capacity(groups.len());
        for (group, indices) in groups.iter().enumerate() {
            let mut mesh = FMesh::default();
            let mut remap = HashMap::new();
            let mut external = Vec::with_capacity(indices.len() * 3);
            for &index in indices {
                let mut face = self.mesh.triangles[index.0 as usize];
                for (step, v) in face.vertices.iter_mut().enumerate() {
                    *v = *remap.entry(*v).or_insert_with(|| {
                        let id = FVertexIndex(mesh.vertices.len() as u32);
                        mesh.vertices.push(self.mesh.vertices[v.0 as usize].clone());
                        id
                    });
                    let edge = FEdgeIndex(index.0 * 3 + step as u32);
                    let outside = adjacency
                        .neighbors(edge)
                        .iter()
                        .filter(|e| owners[e.0 as usize / 3] != Some(group))
                        .count();
                    external.push(
                        self.external_edges[edge.0 as usize].saturating_add(outside.min(255) as u8),
                    );
                }
                mesh.triangles.push(face);
            }
            result.push(
                Self::new(mesh, self.format, external)
                    .map_err(|e| format!("Split group {group}: {e}"))?,
            );
        }
        Ok(result)
    }

    /// Join children in traversal order and remove edges internal to the merged group.
    pub fn merge(children: &[&Self]) -> Result<Self, String> {
        if children.is_empty() {
            return Err("Cannot merge an empty cluster group".into());
        }
        let format = children
            .iter()
            .fold(FVertexFormat::default(), |f, c| f.union(c.format));
        let mut mesh = FMesh::default();
        let mut lookup: HashMap<[u32; 3], smallvec::SmallVec<[FVertexIndex; 2]>> = HashMap::new();
        let mut external_edges = Vec::new();
        let mut owners = Vec::new();
        let mut bounds = [[f32::MAX; 3], [-f32::MAX; 3]];
        let mut surface_area = 0.;
        for (index, child) in children.iter().enumerate() {
            include(&mut bounds, child.bounds[0]);
            include(&mut bounds, child.bounds[1]);
            surface_area += child.surface_area;
            for &src in &child.mesh.triangles {
                let mut face = src;
                for v in &mut face.vertices {
                    let vertex =
                        format.copy_attributes(child.format, &child.mesh.vertices[v.0 as usize]);
                    let key = vertex
                        .position
                        .map(|v| if v == 0. { 0 } else { v.to_bits() });
                    let chain = lookup.entry(key).or_default();
                    *v = chain
                        .iter()
                        .rev()
                        .copied()
                        .find(|id| mesh.vertices[id.0 as usize] == vertex)
                        .unwrap_or_else(|| {
                            let id = FVertexIndex(mesh.vertices.len() as u32);
                            mesh.vertices.push(vertex);
                            chain.push(id);
                            id
                        });
                }
                mesh.triangles.push(face);
                owners.push(index);
            }
            external_edges.extend_from_slice(&child.external_edges);
        }
        let mut merged = Self {
            mesh,
            format,
            external_edges,
            bounds,
            surface_area,
        };
        let adjacency = merged.build_adjacency();
        for (edge, degree) in merged.external_edges.iter_mut().enumerate() {
            let absorbed = adjacency
                .neighbors(FEdgeIndex(edge as u32))
                .iter()
                .filter(|other| owners[edge / 3] != owners[other.0 as usize / 3])
                .count();
            *degree = degree.saturating_sub(absorbed.min(255) as u8);
        }
        Ok(merged)
    }
}

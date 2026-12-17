use crate::cluster;
use hashbrown::HashMap;
use smallvec::SmallVec;
use std::array::from_fn;

pub struct FFallbackMeshInput<'a> {
    pub positions: &'a [[f32; 3]],
    pub triangles: &'a [[usize; 3]],
    pub normals: &'a [[[f32; 3]; 3]],
    pub uv0: &'a [[[f32; 2]; 3]],
    pub polygon_groups: &'a [usize],
}

pub struct FFallbackMeshOutput {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[usize; 3]>,
    pub normals: Vec<[[f32; 3]; 3]>,
    pub uv0: Vec<[[f32; 2]; 3]>,
    pub polygon_groups: Vec<usize>,
}

/// Normalize a direction vector or return unit Z when degenerate.
fn safe_normal(v: [f32; 3]) -> [f32; 3] {
    let len2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len2 > 1e-12 && len2.is_finite() {
        let inv = len2.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0., 0., 1.]
    }
}

/// Compute a normalized geometric normal for one indexed triangle.
fn face_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    safe_normal([
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ])
}

/// Pack indexed position and quantized corner attributes into a deduplicated key.
fn vertex_key(pos: usize, normal: [f32; 3], uv: Option<[f32; 2]>) -> (usize, [u32; 3], [u32; 2]) {
    let n = normal.map(|x| if x == 0. { 0 } else { x.to_bits() });
    let t = uv
        .unwrap_or([0.; 2])
        .map(|x| if x == 0. { 0 } else { x.to_bits() });
    (pos, n, t)
}

/// Convert indexed source corners into a welded cluster mesh ready for simplification.
fn build_cluster_mesh(input: &FFallbackMeshInput<'_>) -> Result<(cluster::FCluster, bool), String> {
    let has_uv = input.uv0.len() == input.triangles.len();
    let has_normals = input.normals.len() == input.triangles.len();
    let mut map: HashMap<(usize, [u32; 3], [u32; 2]), cluster::FVertexIndex> = HashMap::new();
    let mut vertices = Vec::new();
    let mut triangles = Vec::with_capacity(input.triangles.len());
    for (face_id, &tri) in input.triangles.iter().enumerate() {
        let [pa, pb, pc] = tri.map(|i| input.positions[i]);
        let fallback_n = face_normal(pa, pb, pc);
        let tri_normals = if has_normals {
            input.normals[face_id].map(safe_normal)
        } else {
            [fallback_n; 3]
        };
        let corners = from_fn(|c| {
            let uv = has_uv.then(|| {
                let raw = input.uv0[face_id][c];
                [
                    if raw[0].is_finite() { raw[0] } else { 0. },
                    if raw[1].is_finite() { raw[1] } else { 0. },
                ]
            });
            let key = vertex_key(tri[c], tri_normals[c], uv);
            *map.entry(key).or_insert_with(|| {
                let id = cluster::FVertexIndex(vertices.len() as u32);
                let mut attributes = SmallVec::from_slice(&tri_normals[c]);
                if let Some(st) = uv {
                    attributes.extend_from_slice(&st);
                }
                vertices.push(cluster::FVertex {
                    position: input.positions[tri[c]],
                    attributes,
                });
                id
            })
        });
        let material = input.polygon_groups.get(face_id).copied().unwrap_or(0) as u32;
        triangles.push(cluster::FTriangle {
            vertices: corners,
            material,
        });
    }
    let format = cluster::FVertexFormat {
        tangents: false,
        colors: false,
        tex_coords: u8::from(has_uv),
        bone_influences: 0,
        cloth_triangle: false,
    };
    let external = vec![0u8; triangles.len() * 3];
    let cluster = cluster::FCluster::new(
        cluster::FMesh {
            vertices,
            triangles,
        },
        format,
        external,
    )?;
    Ok((cluster, has_uv))
}

/// Unpack simplified vertices and triangles back into separate position and corner streams.
fn unpack_fallback_mesh(cluster: cluster::FCluster, has_uv: bool) -> FFallbackMeshOutput {
    let positions: Vec<[f32; 3]> = cluster.mesh.vertices.iter().map(|v| v.position).collect();
    let count = cluster.mesh.triangles.len();
    let mut triangles = Vec::with_capacity(count);
    let mut normals = Vec::with_capacity(count);
    let mut uv0 = if has_uv {
        Vec::with_capacity(count)
    } else {
        Vec::new()
    };
    let mut polygon_groups = Vec::with_capacity(count);
    for face in &cluster.mesh.triangles {
        triangles.push(face.vertices.map(|v| v.0 as usize));
        normals.push(face.vertices.map(|v| {
            let attr = &cluster.mesh.vertices[v.0 as usize].attributes;
            safe_normal([attr[0], attr[1], attr[2]])
        }));
        if has_uv {
            uv0.push(face.vertices.map(|v| {
                let attr = &cluster.mesh.vertices[v.0 as usize].attributes;
                [attr[3], attr[4]]
            }));
        }
        polygon_groups.push((face.material & 0x00ffffff) as usize);
    }
    FFallbackMeshOutput {
        positions,
        triangles,
        normals,
        uv0,
        polygon_groups,
    }
}

/// Compute the world-unit surface error tolerance using UE6 Nanite fallback bounds scaling.
fn fallback_error_budget(cluster: &cluster::FCluster, relative_error: f32) -> f32 {
    if relative_error <= 0. {
        return 0.;
    }
    let dx = (cluster.bounds[1][0] - cluster.bounds[0][0]).max(0.);
    let dy = (cluster.bounds[1][1] - cluster.bounds[0][1]).max(0.);
    let dz = (cluster.bounds[1][2] - cluster.bounds[0][2]).max(0.);
    let bounds_area = 2. * (dx * dy + dx * dz + dy * dz);
    let area = (2. * cluster.surface_area).min(bounds_area);
    relative_error * 0.01 * area.max(0.).sqrt()
}

/// Build a decimated fallback representation for ray tracing and surface cache capture.
pub fn build_fallback_mesh(
    input: &FFallbackMeshInput<'_>,
    percent_triangles: f32,
    relative_error: f32,
) -> Result<Option<FFallbackMeshOutput>, String> {
    let count = input.triangles.len() as u32;
    let target_tris = ((count as f32 * percent_triangles.clamp(0., 1.)) as u32).max(64);
    let min_tris = target_tris.min(256);
    if min_tris >= count || (percent_triangles >= 1. && relative_error <= 0.) {
        return Ok(None);
    }
    let (cluster, has_uv) = build_cluster_mesh(input)?;
    let target_error = fallback_error_budget(&cluster, relative_error);
    if target_tris >= count && target_error <= 0. {
        return Ok(None);
    }
    let settings = cluster::FClusterSettings {
        lerp_uvs: true,
        max_edge_length_factor: 0.,
        vertex_degree_cutoff: 0,
    };
    let (simplified, _) =
        cluster.simplify_triangles(settings, target_tris, target_error, min_tris)?;
    if simplified.mesh.triangles.len() as u32 >= count {
        return Ok(None);
    }
    Ok(Some(unpack_fallback_mesh(simplified, has_uv)))
}

use crate::mesh::{FStaticMeshInstance, FStaticMeshSection, Triangle};
use geometry_core::TMeshAABBTree3;
use mesh_description::FMeshDescription;
use render_core::{FShaderParameters, vertex::FRayTracingGeometrySegmentFlags};
use std::array::from_fn;
use std::ops::Range;
use std::sync::OnceLock;
use ue_core::transform::FTransform;

pub(crate) struct FStaticMeshFallback {
    pub(crate) faces: Vec<Triangle>,
    pub(crate) normals: Vec<Triangle>,
    pub(crate) uv0: Vec<[[f32; 2]; 3]>,
    pub(crate) groups: Vec<usize>,
    card_instances: Vec<(Range<usize>, Option<usize>)>,
    card_starts: Vec<usize>,
    section_groups: Vec<usize>,
    section_triangles: Vec<Vec<usize>>,
    section_trees: Vec<OnceLock<TMeshAABBTree3>>,
    section_packed: Vec<OnceLock<FShaderParameters>>,
    pub(crate) tree: TMeshAABBTree3,
    packed: OnceLock<FShaderParameters>,
}

/// Build a Nanite fallback mesh description when simplification is requested by mesh settings.
pub(crate) fn build_render_fallback(
    mesh: &FMeshDescription,
    settings: &crate::engine_types::FMeshNaniteSettings,
) -> Result<Option<FMeshDescription>, String> {
    if !settings.is_fallback_reduced() {
        return Ok(None);
    }
    let (percent, relative_error) = settings.fallback_parameters();
    let input = nanite_builder::nanite_builder::FFallbackMeshInput {
        positions: &mesh.positions,
        triangles: &mesh.triangles,
        normals: &mesh.normals,
        uv0: &mesh.uv0,
        polygon_groups: &mesh.polygon_groups,
    };
    let Some(output) =
        nanite_builder::nanite_builder::build_fallback_mesh(&input, percent, relative_error)?
    else {
        return Ok(None);
    };
    Ok(Some(FMeshDescription {
        positions: output.positions,
        triangles: output.triangles,
        normals: output.normals,
        uv0: output.uv0,
        polygon_groups: output.polygon_groups,
        materials: mesh.materials.clone(),
        colors: Vec::new(),
        tangents: Vec::new(),
        extra_uvs: Vec::new(),
    }))
}

impl FStaticMeshFallback {
    /// Build transformed fallback geometry and acceleration tree ready for section binding.
    pub(crate) fn from_source(
        source: &FMeshDescription,
        t: FTransform,
        card_instances: Vec<(Range<usize>, Option<usize>)>,
    ) -> Result<Self, String> {
        let mut faces = Vec::with_capacity(source.triangles.len());
        for tri in &source.triangles {
            let face = tri.map(|i| {
                t.position(source.positions[i].map(f64::from))
                    .map(|v| v as f32)
            });
            if face.iter().flatten().any(|v| !v.is_finite()) {
                return Err("Fallback vertex overflow".into());
            }
            faces.push(face);
        }
        let normals = FStaticMeshInstance::world_normals(&source.normals, t);
        let tree = TMeshAABBTree3::build(&faces);
        let max_card = card_instances
            .iter()
            .filter_map(|&(_, id)| id)
            .max()
            .map_or(0, |id| id + 1);
        let mut card_starts = vec![0; max_card];
        for &(ref range, id) in &card_instances {
            if let Some(slot) = id.and_then(|id| card_starts.get_mut(id)) {
                *slot = range.start;
            }
        }
        Ok(Self {
            faces,
            normals,
            uv0: source.uv0.clone(),
            groups: source.polygon_groups.clone(),
            card_instances,
            card_starts,
            section_groups: Vec::new(),
            section_triangles: Vec::new(),
            section_trees: Vec::new(),
            section_packed: Vec::new(),
            tree,
            packed: OnceLock::new(),
        })
    }

    /// Partition fallback faces into the same polygon-group order as the primary sections.
    pub(crate) fn bind_sections(&mut self, sections: &[FStaticMeshSection]) {
        self.section_groups = sections.iter().map(|s| s.polygon_group).collect();
        self.section_triangles = vec![Vec::new(); sections.len()];
        for (face, &group) in self.groups.iter().enumerate() {
            if let Ok(index) = self.section_groups.binary_search(&group) {
                self.section_triangles[index].push(face);
            }
        }
        self.section_trees = (0..sections.len()).map(|_| OnceLock::new()).collect();
        self.section_packed = (0..sections.len()).map(|_| OnceLock::new()).collect();
        let _ = self.packed.take();
    }

    /// Resolve the section slot index by polygon group using sorted search.
    fn section_slot(&self, polygon_group: usize) -> Option<usize> {
        self.section_groups.binary_search(&polygon_group).ok()
    }

    /// Return the first fallback triangle index owned by the given card instance.
    pub(crate) fn card_first_face(&self, card_index: usize) -> usize {
        self.card_starts.get(card_index).copied().unwrap_or(0)
    }

    /// Map a fallback face index back to its Lumen card instance owner.
    pub(crate) fn card_instance(&self, face: usize, has_cards: bool) -> Option<usize> {
        if !has_cards {
            return None;
        }
        if self.card_instances.is_empty() {
            return Some(0);
        }
        let slot = self
            .card_instances
            .partition_point(|(range, _)| range.end <= face);
        self.card_instances
            .get(slot)
            .filter(|(range, _)| range.contains(&face))
            .and_then(|&(_, id)| id)
    }

    /// Count fallback faces for a single section or the full fallback mesh.
    pub(crate) fn face_count(&self, polygon_group: Option<usize>) -> usize {
        match polygon_group.and_then(|g| self.section_slot(g)) {
            Some(i) => self.section_triangles[i].len(),
            None => self.faces.len(),
        }
    }

    /// Map a batch-relative fallback slot back to the fallback face index.
    pub(crate) fn face_index(&self, polygon_group: Option<usize>, slot: usize) -> usize {
        match polygon_group.and_then(|g| self.section_slot(g)) {
            Some(i) => self.section_triangles[i][slot],
            None => slot,
        }
    }

    /// Count packed BVH and triangle rows matching the owner stride convention.
    pub(crate) fn layout(&self, stride: usize, polygon_group: Option<usize>) -> (usize, usize) {
        match polygon_group.and_then(|g| self.section_slot(g)) {
            Some(i) => (
                self.section_tree(i).nodes.len() * 2 + self.section_triangles[i].len() * stride,
                stride,
            ),
            None => (
                self.tree.nodes.len() * 2 + self.faces.len() * stride,
                stride,
            ),
        }
    }

    /// Return source face indices in BVH traversal order for ray tracing.
    pub(crate) fn face_order(&self, polygon_group: Option<usize>) -> &[usize] {
        match polygon_group.and_then(|g| self.section_slot(g)) {
            Some(i) => &self.section_tree(i).triangles,
            None => &self.tree.triangles,
        }
    }

    /// Return the per-section hierarchy built lazily over fallback triangles.
    fn section_tree(&self, index: usize) -> &TMeshAABBTree3 {
        self.section_trees[index].get_or_init(|| {
            let faces: Vec<_> = self.section_triangles[index]
                .iter()
                .map(|&i| self.faces[i])
                .collect();
            let mut tree = TMeshAABBTree3::build(&faces);
            for slot in &mut tree.triangles {
                *slot = self.section_triangles[index][*slot];
            }
            tree
        })
    }

    /// Return or build packed hardware ray tracing buffers for the mesh or one section.
    pub(crate) fn geometry(
        &self,
        owner: &FStaticMeshInstance,
        stride: usize,
        has_cards: bool,
        polygon_group: Option<usize>,
    ) -> &FShaderParameters {
        match polygon_group.and_then(|g| self.section_slot(g)) {
            Some(i) => self.section_packed[i]
                .get_or_init(|| self.pack_tree(owner, self.section_tree(i), stride, has_cards)),
            None => self
                .packed
                .get_or_init(|| self.pack_tree(owner, &self.tree, stride, has_cards)),
        }
    }

    /// Resolve per-face segment flags via the owning card interval and section polygon group.
    fn segment_flags(
        &self,
        owner: &FStaticMeshInstance,
        card_id: usize,
        face: usize,
    ) -> FRayTracingGeometrySegmentFlags {
        let group = self.groups.get(face).copied().unwrap_or(0);
        owner.fallback_segment_flags(card_id, group)
    }

    /// Serialize nodes and leaf triangles matching the engine inline RT layout.
    fn pack_tree(
        &self,
        owner: &FStaticMeshInstance,
        tree: &TMeshAABBTree3,
        stride: usize,
        has_cards: bool,
    ) -> FShaderParameters {
        let mut data = FShaderParameters::default();
        for node in &tree.nodes {
            let pad: [f32; 3] =
                from_fn(|i| 0.001 + node.min[i].abs().max(node.max[i].abs()) * f32::EPSILON * 4.);
            data.push(
                from_fn(|i| node.min[i] - pad[i]),
                f32::from_bits((node.skip * 2 + node.end * stride) as u32),
            );
            data.push(from_fn(|i| node.max[i] + pad[i]), node.count as f32);
            for &face in &tree.triangles[node.end - node.count..node.end] {
                let [a, b, c] = self.faces[face];
                let [na, nb, nc] = self.normals.get(face).copied().unwrap_or_default();
                data.push_vertex(a, na);
                data.push_vertex(from_fn(|axis| b[axis] - a[axis]), nb);
                data.push_vertex(from_fn(|axis| c[axis] - a[axis]), nc);
                if stride == 5 {
                    let [p, q, r] = self.uv0.get(face).copied().unwrap_or_default();
                    let instance_id = self.card_instance(face, has_cards);
                    let id_bits = instance_id.map_or(u32::MAX, |id| id as u32);
                    let segment = instance_id
                        .map(|id| self.segment_flags(owner, id, face))
                        .unwrap_or_default();
                    data.push([p[0], p[1], q[0]], q[1]);
                    data.push(
                        [r[0], r[1], f32::from_bits(id_bits)],
                        f32::from_bits(segment.bits()),
                    );
                }
            }
        }
        data
    }
}

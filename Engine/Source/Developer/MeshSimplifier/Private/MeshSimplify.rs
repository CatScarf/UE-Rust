#[path = "Quadric.rs"]
mod quadric;

use hashbrown::{HashMap, HashSet};
use quadric::{FEdgeQuadric, FQuadric, FQuadricAttr, FQuadricAttrOptimizer};
use smallvec::SmallVec;
use std::array::from_fn;
use ue_core::binary_heap::FBinaryHeap;

type Point = [f32; 3];
type Channels = SmallVec<[f32; 16]>;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct FVertexIndex(pub u32);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct FTriangleIndex(u32);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct FPairIndex(u32);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct FCorner(u32);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct FPositionKey([u32; 3]);

impl FPositionKey {
    /// Give both signed representations of zero the same spatial key.
    fn new(p: Point) -> Self {
        Self(p.map(|x| if x == 0. { 0 } else { x.to_bits() }))
    }

    /// Restore the exact source position represented by this key.
    fn point(self) -> Point {
        self.0.map(f32::from_bits)
    }

    /// Order candidate endpoints using the engine's three-word Murmur hash.
    fn hash_position(self) -> u32 {
        let mut h = 0u32;
        for word in self.0 {
            let v = word
                .wrapping_mul(0xcc9e2d51)
                .rotate_left(15)
                .wrapping_mul(0x1b873593);
            h = (h ^ v)
                .rotate_left(13)
                .wrapping_mul(5)
                .wrapping_add(0xe6546b64);
        }
        h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
        h ^ (h >> 16)
    }
}

impl FCorner {
    /// Locate a corner in the stable input triangle array.
    fn new(face: FTriangleIndex, offset: usize) -> Self {
        Self(face.0 * 3 + offset as u32)
    }
    /// Return the triangle that owns this corner.
    fn face(self) -> FTriangleIndex {
        FTriangleIndex(self.0 / 3)
    }
    /// Advance locally while keeping the original triangle winding.
    fn slot(self, step: usize) -> usize {
        (self.0 as usize + step) % 3
    }
}

/// Subtract positions before converting into double-precision quadric coordinates.
fn delta(p: Point, q: Point) -> Point {
    from_fn(|i| p[i] - q[i])
}
/// Measure the squared length in source precision.
fn squared(p: Point) -> f32 {
    dot(p, p)
}
/// Compute a three-axis inner product in component order.
fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// Form an oriented triangle normal for winding checks.
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct FVertex {
    pub position: Point,
    pub attributes: Channels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FTriangle {
    pub vertices: [FVertexIndex; 3],
    pub material: u32,
}

#[derive(Debug, Default)]
pub struct FMesh {
    pub vertices: Vec<FVertex>,
    pub triangles: Vec<FTriangle>,
}

impl FMesh {
    /// Check topology and dimensions before allocating the per-corner tables.
    pub fn validate(&self, attributes: usize) -> Result<(), String> {
        if self.vertices.len() > u32::MAX as usize || self.triangles.len() > u32::MAX as usize / 3 {
            return Err("Mesh exceeds 32-bit topology capacity".into());
        }
        for (i, v) in self.vertices.iter().enumerate() {
            if v.attributes.len() != attributes
                || !v
                    .position
                    .iter()
                    .chain(&v.attributes)
                    .all(|x| x.is_finite())
            {
                return Err(format!("Invalid vertex {i} for {attributes} attributes"));
            }
        }
        for (i, t) in self.triangles.iter().enumerate() {
            for v in t.vertices {
                if v.0 as usize >= self.vertices.len() {
                    return Err(format!("Missing vertex {v:?} in triangle {i}"));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FReductionTarget {
    pub vertices: u32,
    pub triangles: u32,
    pub error_squared: f32,
    pub min_vertices: u32,
    pub min_triangles: u32,
    pub max_error_squared: f32,
}

impl FReductionTarget {
    /// Stop at the first hard bound or after all three soft targets are satisfied.
    fn reached(self, vertices: u32, triangles: u32, error: f32) -> bool {
        (vertices <= self.vertices && triangles <= self.triangles && error >= self.error_squared)
            || vertices <= self.min_vertices
            || triangles <= self.min_triangles
            || error >= self.max_error_squared
    }
}

pub struct FSettings<'a> {
    pub weights: &'a [f32],
    pub edge_weight: f32,
    pub degree_limit: u32,
    pub degree_penalty: f32,
    pub degree_cutoff: u32,
    pub inversion_penalty: f32,
    pub limit_error_to_surface_area: bool,
    pub max_edge_length_factor: f32,
    pub position_attributes: &'a [std::ops::Range<usize>],
}

impl<'a> FSettings<'a> {
    /// Initialize the common mesh simplification policy for a channel layout.
    pub fn new(weights: &'a [f32]) -> Self {
        Self {
            weights,
            edge_weight: 2.,
            degree_limit: 24,
            degree_penalty: 0.5,
            degree_cutoff: 0,
            inversion_penalty: 100.,
            limit_error_to_surface_area: true,
            max_edge_length_factor: 0.,
            position_attributes: &[],
        }
    }
}

#[derive(Default)]
struct FAdjacency {
    vertices: SmallVec<[FVertexIndex; 2]>,
    corners: SmallVec<[FCorner; 8]>,
    endpoints: [SmallVec<[FPairIndex; 4]>; 2],
}

#[derive(Default)]
struct FPairQueue {
    pairs: Vec<[FPositionKey; 2]>,
    heap: FBinaryHeap<u32>,
}

#[derive(Default)]
struct FWedgeSet {
    adjacent: SmallVec<[FTriangleIndex; 16]>,
    parents: SmallVec<[usize; 16]>,
    endpoints: [SmallVec<[(FVertexIndex, usize); 8]>; 2],
    degree: u32,
}

impl FWedgeSet {
    /// Find the connected component of an adjacent triangle.
    fn root(&self, mut index: usize) -> usize {
        while self.parents[index] != index {
            index = self.parents[index];
        }
        index
    }

    /// Join faces sharing the same vertex record on either side of a collapse.
    fn insert(&mut self, side: usize, face: FTriangleIndex, vertex: FVertexIndex) {
        let index = self
            .adjacent
            .iter()
            .position(|&t| t == face)
            .unwrap_or_else(|| {
                let i = self.adjacent.len();
                self.adjacent.push(face);
                self.parents.push(i);
                i
            });
        if let Some(&(_, previous)) = self.endpoints[side].iter().find(|(v, _)| *v == vertex) {
            let a = self.root(index);
            let b = self.root(previous);
            self.parents[a] = b;
        } else {
            self.endpoints[side].push((vertex, index));
        }
    }

    /// Assign dense attribute slots in first-encounter order.
    fn partition(&mut self) -> usize {
        let mut groups = SmallVec::<[usize; 8]>::new();
        let roots: SmallVec<[usize; 16]> = (0..self.parents.len()).map(|i| self.root(i)).collect();
        for (index, root) in roots.into_iter().enumerate() {
            self.parents[index] = groups.iter().position(|&v| v == root).unwrap_or_else(|| {
                groups.push(root);
                groups.len() - 1
            });
        }
        groups.len()
    }
}

struct FMerge {
    set: FWedgeSet,
    position: Point,
    channels: Vec<Channels>,
    cost: f32,
    penalty: f32,
}

#[derive(Default)]
struct FFaceState {
    quadric: FQuadricAttr,
    edges: [Option<FEdgeQuadric>; 3],
    removed: bool,
}

pub struct FMeshSimplifier<'a> {
    mesh: FMesh,
    settings: FSettings<'a>,
    refs: Vec<u32>,
    faces: Vec<FFaceState>,
    lookup: HashMap<FPositionKey, FAdjacency>,
    locked: HashSet<FPositionKey>,
    queue: FPairQueue,
    vertices: u32,
    triangles: u32,
    backup: Option<([FVertex; 3], u32, f32)>,
    input_area: f32,
}

impl<'a> FMeshSimplifier<'a> {
    /// Build stable spatial chains in vertex order followed by triangle-corner order.
    pub fn new(mesh: FMesh, settings: FSettings<'a>) -> Result<Self, String> {
        mesh.validate(settings.weights.len())
            .map_err(|e| format!("Validate simplifier source: {e}"))?;
        if settings
            .position_attributes
            .iter()
            .any(|v| v.start > v.end || v.end > settings.weights.len())
            || settings.weights.iter().any(|v| !v.is_finite())
        {
            return Err("Invalid reduction attribute layout".into());
        }
        let mut result = Self {
            vertices: 0,
            triangles: mesh.triangles.len() as u32,
            refs: vec![0; mesh.vertices.len()],
            faces: (0..mesh.triangles.len())
                .map(|_| FFaceState::default())
                .collect(),
            lookup: HashMap::with_capacity(mesh.vertices.len()),
            locked: HashSet::new(),
            mesh,
            settings,
            queue: FPairQueue::default(),
            backup: None,
            input_area: 0.,
        };
        for i in 0..result.mesh.vertices.len() {
            let v = FVertexIndex(i as u32);
            result
                .lookup
                .entry(result.key(v))
                .or_default()
                .vertices
                .push(v);
        }
        for i in 0..result.triangles * 3 {
            let corner = FCorner(i);
            let v = result.vertex_at(corner, 0);
            let key = result.key(v);
            result.refs[v.0 as usize] += 1;
            result.lookup.entry(key).or_default().corners.push(corner);
            let pair = [key, result.key(result.vertex_at(corner, 1))];
            let id = FPairIndex(result.queue.pairs.len() as u32);
            if let Some(pair) = result.link_pair(id, pair) {
                result.queue.pairs.push(pair);
            }
        }
        result.vertices = result.refs.iter().filter(|&&n| n > 0).count() as u32;
        Ok(result)
    }

    /// Protect all wedges sharing the supplied spatial position.
    pub fn lock_position(&mut self, p: Point) {
        self.locked.insert(FPositionKey::new(p));
    }

    /// Resolve the vertex at a cyclic offset from a corner.
    fn vertex_at(&self, c: FCorner, step: usize) -> FVertexIndex {
        self.mesh.triangles[c.face().0 as usize].vertices[c.slot(step)]
    }

    /// Read the canonical position shared by a vertex's incident corners.
    fn key(&self, v: FVertexIndex) -> FPositionKey {
        FPositionKey::new(self.mesh.vertices[v.0 as usize].position)
    }

    /// Link a unique pair in both endpoint tables after canonicalizing its order.
    fn link_pair(
        &mut self,
        id: FPairIndex,
        mut keys: [FPositionKey; 2],
    ) -> Option<[FPositionKey; 2]> {
        if keys[0].hash_position() > keys[1].hash_position() {
            keys.swap(0, 1);
        }
        let first = self.lookup.entry(keys[0]).or_default();
        if first.endpoints[0]
            .iter()
            .any(|p| self.queue.pairs[p.0 as usize] == keys)
        {
            return None;
        }
        first.endpoints[0].push(id);
        self.lookup.entry(keys[1]).or_default().endpoints[1].push(id);
        Some(keys)
    }

    /// Detach both spatial links before moving a pair or retiring it.
    fn unlink_pair(&mut self, id: FPairIndex) -> [FPositionKey; 2] {
        let pair = self.queue.pairs[id.0 as usize];
        for (i, key) in pair.iter().enumerate() {
            if let Some(node) = self.lookup.get_mut(key) {
                node.endpoints[i].retain(|&mut p| p != id);
            }
        }
        pair
    }

    /// Decrement the live reference count and release an unused spatial entry.
    fn release(&mut self, v: FVertexIndex) {
        let count = &mut self.refs[v.0 as usize];
        *count -= 1;
        if *count == 0 {
            self.vertices -= 1;
            let key = self.key(v);
            if let Some(node) = self.lookup.get_mut(&key) {
                node.vertices.retain(|&mut i| i != v);
            }
        }
    }

    /// Remove all three corners without shifting any live triangle indices.
    fn remove(&mut self, face: FTriangleIndex) {
        for i in 0..3 {
            let c = FCorner::new(face, i);
            let v = self.vertex_at(c, 0);
            let key = self.key(v);
            if let Some(node) = self.lookup.get_mut(&key) {
                node.corners.retain(|&mut k| k != c);
            }
            self.release(v);
        }
        self.triangles -= 1;
        self.faces[face.0 as usize].removed = true;
    }

    /// Merge equal vertex records while keeping attribute discontinuities separate.
    fn deduplicate(&mut self, corner: FCorner) {
        let v = self.vertex_at(corner, 0);
        let key = self.key(v);
        let vertex = &self.mesh.vertices[v.0 as usize];
        let other = self.lookup[&key]
            .vertices
            .iter()
            .rev()
            .copied()
            .take_while(|&u| u != v)
            .find(|u| self.refs[u.0 as usize] > 0 && self.mesh.vertices[u.0 as usize] == *vertex);
        if let Some(u) = other {
            self.release(v);
            self.refs[u.0 as usize] += 1;
            self.mesh.triangles[corner.face().0 as usize].vertices[corner.slot(0)] = u;
        }
    }

    /// Test cyclic duplicates while preserving oppositely wound triangles.
    fn duplicate(&self, face: FTriangleIndex) -> bool {
        let ids = self.mesh.triangles[face.0 as usize].vertices;
        self.lookup[&self.key(ids[0])]
            .corners
            .iter()
            .any(|&c| c.face() != face && ids == from_fn(|i| self.vertex_at(c, i)))
    }

    /// Repair a changed triangle and rebuild its attribute gradients.
    fn fix_face(&mut self, face: FTriangleIndex) {
        let slot = face.0 as usize;
        let p = self.mesh.triangles[slot]
            .vertices
            .map(|v| self.mesh.vertices[v.0 as usize].position);
        if p[0] == p[1] || p[1] == p[2] || p[2] == p[0] {
            self.remove(face);
            return;
        }
        for i in 0..3 {
            self.deduplicate(FCorner::new(face, i));
        }
        if self.duplicate(face) {
            self.remove(face);
            return;
        }
        let attributes = self.mesh.triangles[slot]
            .vertices
            .map(|v| self.mesh.vertices[v.0 as usize].attributes.as_slice());
        self.faces[slot].quadric = FQuadricAttr::triangle(p, attributes, self.settings.weights);
    }

    /// Give split edges half weight and suppress material-continuous interior edges.
    fn boundary(&self, c: FCorner) -> Option<FEdgeQuadric> {
        let a = self.vertex_at(c, 0);
        let b = self.vertex_at(c, 1);
        let [p, q] = [a, b].map(|v| self.key(v));
        let material = self.mesh.triangles[c.face().0 as usize].material;
        let mut weight = self.settings.edge_weight;
        for &other in self.lookup[&q].corners.iter().rev() {
            let end = self.vertex_at(other, 1);
            if end == a
                && self.vertex_at(other, 0) == b
                && self.mesh.triangles[other.face().0 as usize].material == material
            {
                return None;
            }
            if self.key(end) == p {
                weight = self.settings.edge_weight * 0.5;
            }
        }
        Some(FEdgeQuadric::new(p.point(), q.point(), weight))
    }

    /// Refresh the directed seam constraints of a surviving triangle.
    fn update_edges(&mut self, face: FTriangleIndex) {
        if !self.faces[face.0 as usize].removed {
            self.faces[face.0 as usize].edges = from_fn(|i| self.boundary(FCorner::new(face, i)));
        }
    }

    /// Gather incident triangles from both ends with the most recent corner first.
    fn gather(&self, pair: [FPositionKey; 2]) -> FWedgeSet {
        let mut set = FWedgeSet::default();
        for (side, key) in pair.iter().enumerate() {
            for &corner in self.lookup[key].corners.iter().rev() {
                set.degree += 1;
                if self.settings.degree_cutoff == 0 || set.degree <= self.settings.degree_cutoff {
                    set.insert(side, corner.face(), self.vertex_at(corner, 0));
                }
            }
        }
        set
    }

    /// Locate triangles where the collapse moves exactly one corner.
    fn single_corner(&self, face: FTriangleIndex, pair: [FPositionKey; 2]) -> Option<[Point; 3]> {
        let indices = self.mesh.triangles[face.0 as usize].vertices;
        let mut selected = None;
        for (i, &v) in indices.iter().enumerate() {
            if pair.contains(&self.key(v)) {
                if selected.is_some() {
                    return None;
                }
                selected = Some(i);
            }
        }
        let i = selected?;
        Some(from_fn(|j| {
            self.mesh.vertices[indices[(i + j) % 3].0 as usize].position
        }))
    }

    /// Sum face and edge errors in pair-local space and retain the one-ring bounds.
    fn forms(
        &self,
        pair: [FPositionKey; 2],
        set: &FWedgeSet,
        wedges: &mut [FQuadricAttr],
    ) -> (FQuadric, [Point; 2]) {
        let mut edge = FQuadric::default();
        let mut low = [f32::MAX; 3];
        let mut high = [-f32::MAX; 3];
        let base = pair[0].point();
        for (&face, &group) in set.adjacent.iter().zip(&set.parents) {
            let state = &self.faces[face.0 as usize];
            let indices = self.mesh.triangles[face.0 as usize].vertices;
            let first = &self.mesh.vertices[indices[0].0 as usize];
            wedges[group].add_rebased(
                &state.quadric,
                delta(first.position, base),
                &first.attributes,
                self.settings.weights,
            );
            for (i, &v) in indices.iter().enumerate() {
                let p = self.mesh.vertices[v.0 as usize].position;
                low = from_fn(|j| low[j].min(p[j]));
                high = from_fn(|j| high[j].max(p[j]));
                if let Some(q) = &state.edges[i]
                    && (pair.contains(&self.key(v))
                        || pair.contains(&self.key(indices[(i + 1) % 3])))
                {
                    edge.add_edge(q, delta(p, base));
                }
            }
        }
        (edge, [low, high])
    }

    /// Reject distant minimizers and any reversal of a surviving face.
    fn valid(
        &self,
        pair: [FPositionKey; 2],
        set: &FWedgeSet,
        [low, high]: [Point; 2],
        point: Point,
    ) -> bool {
        if !point.iter().all(|v| v.is_finite()) {
            return false;
        }
        let outside = from_fn(|i| point[i] - point[i].clamp(low[i], high[i]));
        if squared(outside) > squared(delta(high, low)) * 4. {
            return false;
        }
        for &face in &set.adjacent {
            if let Some([a, b, c]) = self.single_corner(face, pair) {
                let axis = delta(c, b);
                if dot(cross(delta(a, b), axis), cross(delta(point, b), axis)) < 0. {
                    return false;
                }
            }
        }
        true
    }

    /// Preserve shared per-position payloads independently of wedge interpolation.
    fn shared(&self, set: &FWedgeSet, channels: &mut [Channels], closest: usize) {
        if set.endpoints.iter().any(|v| v.is_empty()) {
            return;
        }
        for range in self.settings.position_attributes {
            let same = set.endpoints.iter().all(|group| {
                let first = &self.mesh.vertices[group[0].0.0 as usize].attributes[range.clone()];
                group.iter().all(|(v, _)| {
                    let other = &self.mesh.vertices[v.0 as usize].attributes[range.clone()];
                    first
                        .iter()
                        .zip(other)
                        .all(|(a, b)| a.to_bits() == b.to_bits())
                })
            });
            if same {
                let v = set.endpoints[closest][0].0;
                let source = &self.mesh.vertices[v.0 as usize].attributes[range.clone()];
                for target in channels.iter_mut() {
                    target[range.clone()].copy_from_slice(source);
                }
            }
        }
    }

    /// Enforce the optional post-collapse maximum edge length in squared error units.
    fn constrain_length(
        &self,
        mut error: f32,
        pair: [FPositionKey; 2],
        set: &FWedgeSet,
        position: Point,
    ) -> f32 {
        let factor = self.settings.max_edge_length_factor;
        if factor > 0. {
            for &face in &set.adjacent {
                if let Some([_, a, b]) = self.single_corner(face, pair) {
                    for p in [a, b] {
                        error = error.max(squared(delta(position, p)) / (factor * factor));
                    }
                }
            }
        }
        error
    }

    /// Evaluate the candidate in volume, unconstrained, segment and midpoint order.
    fn evaluate(
        &self,
        pair: [FPositionKey; 2],
        correct: &impl Fn(&mut [f32]),
    ) -> Result<FMerge, f32> {
        if pair[0] == pair[1] {
            return Err(0.);
        }
        let mut set = self.gather(pair);
        if self.settings.degree_cutoff > 0 && set.degree > self.settings.degree_cutoff {
            return Err(1e10 * set.degree as f32);
        }
        if set.degree == 0 || set.degree == self.triangles * 2 {
            return Err(0.);
        }
        let locked = pair.map(|p| self.locked.contains(&p));
        let fixed = locked[0] != locked[1];
        let mut penalty = self.settings.degree_penalty
            * set.degree.saturating_sub(self.settings.degree_limit) as f32;
        if locked == [true, true] {
            penalty += 1e8;
        }
        let weights = self.settings.weights;
        let mut wedges = vec![FQuadricAttr::zero(weights.len()); set.partition()];
        let (edge, bounds) = self.forms(pair, &set, &mut wedges);
        let mut optimizer = FQuadricAttrOptimizer::default();
        for wedge in &wedges {
            optimizer.add_wedge(wedge);
        }
        optimizer.add_geometry(&edge);
        let [a, b] = pair.map(FPositionKey::point);
        let translate = |p: Point| from_fn(|i| p[i] + a[i]);
        let valid = |p: &Point| self.valid(pair, &set, bounds, *p);
        let position = if fixed {
            if locked[0] { a } else { b }
        } else {
            optimizer
                .optimize_volume()
                .map(translate)
                .filter(valid)
                .or_else(|| optimizer.optimize().map(translate).filter(valid))
                .or_else(|| {
                    optimizer
                        .optimize_linear(delta(b, a))
                        .map(translate)
                        .filter(valid)
                })
                .unwrap_or_else(|| from_fn(|i| (a[i] + b[i]) * 0.5))
        };
        if !valid(&position) {
            penalty += self.settings.inversion_penalty;
        }
        let local = delta(position, a);
        let closest = usize::from(squared(local) > squared(delta(position, b)));
        let mut channels = vec![Channels::from_elem(0., weights.len()); wedges.len()];
        if fixed || weights.contains(&0.) {
            for side in [1 - closest, closest] {
                for &(v, index) in &set.endpoints[side] {
                    channels[set.parents[index]]
                        .copy_from_slice(&self.mesh.vertices[v.0 as usize].attributes);
                }
            }
        }
        let mut area = 0f32;
        let mut cost = 0f32;
        for (wedge, values) in wedges.iter().zip(&mut channels) {
            if wedge.area > 1e-8 {
                let mut error = wedge.evaluate(local, values, weights, fixed);
                if !fixed {
                    correct(values);
                }
                if self.settings.limit_error_to_surface_area {
                    error = error.min(wedge.area as f32);
                }
                cost += error;
            }
            area = (f64::from(area) + wedge.area) as f32;
        }
        cost += edge.evaluate(local);
        if self.settings.limit_error_to_surface_area {
            cost = cost.min(area);
            if set.adjacent.len() == 1 || (set.adjacent.len() == 2 && set.degree == 4) {
                cost = area;
            }
        }
        cost = self.constrain_length(cost, pair, &set, position);
        self.shared(&set, &mut channels, closest);
        for (wedge, v) in wedges.iter().zip(&mut channels) {
            if wedge.area <= 1e-8 {
                v.clear();
            }
        }
        Ok(FMerge {
            set,
            position,
            channels,
            cost,
            penalty,
        })
    }

    /// Collect live pairs in endpoint-table and head-to-tail order.
    fn incident(&self, key: FPositionKey) -> SmallVec<[FPairIndex; 16]> {
        self.lookup[&key]
            .endpoints
            .iter()
            .flat_map(|v| v.iter().rev().copied())
            .collect()
    }

    /// Relocate the affected topology and return the pairs that need updated keys.
    fn apply(&mut self, pair: [FPositionKey; 2], merge: FMerge) -> Vec<FPairIndex> {
        let target = FPositionKey::new(merge.position);
        let mut moved = FAdjacency::default();
        let mut pairs = Vec::new();
        let locked = pair.iter().any(|k| self.locked.contains(k));
        for key in pair {
            for id in self.incident(key) {
                self.unlink_pair(id);
                pairs.push(id);
            }
            let node = self.lookup.remove(&key).unwrap_or_default();
            moved.vertices.extend(node.vertices.into_iter().rev());
            moved.corners.extend(node.corners.into_iter().rev());
            self.locked.remove(&key);
        }
        if locked {
            self.locked.insert(target);
        }
        for (side, vertices) in merge.set.endpoints.iter().enumerate() {
            for &(v, index) in vertices {
                let vertex = &mut self.mesh.vertices[v.0 as usize];
                if vertex.position != pair[side].point() {
                    continue;
                }
                vertex.position = merge.position;
                let values = &merge.channels[merge.set.parents[index]];
                if !values.is_empty() {
                    vertex.attributes.copy_from_slice(values);
                }
            }
        }
        let node = self.lookup.entry(target).or_default();
        node.vertices.extend(moved.vertices);
        node.corners.extend(moved.corners);
        for id in pairs {
            let i = id.0 as usize;
            let keys = self.queue.pairs[i].map(|p| if pair.contains(&p) { target } else { p });
            if keys[0] != keys[1]
                && let Some(keys) = self.link_pair(id, keys)
            {
                self.queue.pairs[i] = keys;
            } else {
                self.queue.heap.remove(i);
            }
        }
        let mut pending = Vec::new();
        for &face in &merge.set.adjacent {
            for v in self.mesh.triangles[face.0 as usize].vertices {
                for id in self.incident(self.key(v)) {
                    if self.queue.heap.remove(id.0 as usize).is_some() {
                        pending.push(id);
                    }
                }
            }
        }
        for &face in &merge.set.adjacent {
            self.fix_face(face);
        }
        for &face in &merge.set.adjacent {
            self.update_edges(face);
        }
        pending
    }

    /// Rank nonnegative errors by their order-preserving float bit representation.
    fn enqueue(&mut self, id: FPairIndex, correct: &impl Fn(&mut [f32])) -> Result<(), String> {
        let index = id.0 as usize;
        let error = match self.evaluate(self.queue.pairs[index], correct) {
            Ok(merge) => merge.cost + merge.penalty,
            Err(key) => key,
        };
        if error.is_nan() || error < 0. {
            return Err(format!("Invalid merge error for pair {index}"));
        }
        self.queue
            .heap
            .add(error.to_bits(), index)
            .map_err(|e| format!("Queue pair {index}: {e}"))
    }

    /// Keep the largest original triangle for the fully collapsed fallback.
    fn prepare(&mut self) {
        for i in 0..self.triangles {
            self.fix_face(FTriangleIndex(i));
            let face = &self.faces[i as usize];
            if face.removed {
                continue;
            }
            let area = face.quadric.area as f32;
            self.input_area += area;
            if self.backup.as_ref().is_none_or(|b| area > b.2) {
                let t = self.mesh.triangles[i as usize];
                self.backup = Some((
                    t.vertices.map(|v| self.mesh.vertices[v.0 as usize].clone()),
                    t.material,
                    area,
                ));
            }
        }
        for i in 0..self.faces.len() {
            self.update_edges(FTriangleIndex(i as u32));
        }
    }

    /// Remap remaining vertices and triangles monotonically into dense storage.
    fn compact(mut self, mut error: f32) -> (FMesh, f32) {
        if (self.triangles == 0 || self.vertices < 3)
            && let Some((vertices, material, area)) = self.backup
        {
            error = error.max((self.input_area - area).max(0.));
            let triangle = FTriangle {
                vertices: [0, 1, 2].map(FVertexIndex),
                material,
            };
            return (
                FMesh {
                    vertices: vertices.into(),
                    triangles: vec![triangle],
                },
                error,
            );
        }
        let mut next = 0;
        let mut i = 0;
        self.mesh.vertices.retain(|_| {
            let live = self.refs[i] > 0;
            if live {
                self.refs[i] = next;
                next += 1;
            }
            i += 1;
            live
        });
        let mut states = self.faces.into_iter();
        self.mesh.triangles.retain_mut(|t| {
            if states.next().is_none_or(|s| s.removed) {
                return false;
            }
            t.vertices = t.vertices.map(|v| FVertexIndex(self.refs[v.0 as usize]));
            true
        });
        (self.mesh, error)
    }

    /// Collapse the lowest-cost pair and refresh only its incident neighborhood.
    pub fn simplify(
        mut self,
        target: FReductionTarget,
        correct: impl Fn(&mut [f32]),
    ) -> Result<(FMesh, f32), String> {
        if target.vertices < target.min_vertices
            || target.triangles < target.min_triangles
            || !(0.0..=target.max_error_squared).contains(&target.error_squared)
        {
            return Err("Inconsistent simplification limits".into());
        }
        if self.vertices <= target.min_vertices
            || self.triangles <= target.min_triangles
            || (self.vertices <= target.vertices
                && self.triangles <= target.triangles
                && target.error_squared == 0.)
        {
            return Ok((self.mesh, 0.));
        }
        self.prepare();
        for i in 0..self.queue.pairs.len() {
            self.enqueue(FPairIndex(i as u32), &correct)
                .map_err(|e| format!("Initialize reduction: {e}"))?;
        }
        let mut error = 0f32;
        while let Some((index, key)) = self.queue.heap.top() {
            if f32::from_bits(key) > target.max_error_squared {
                break;
            }
            self.queue.heap.pop();
            let pair = self.unlink_pair(FPairIndex(index as u32));
            let pending = if let Ok(merge) = self.evaluate(pair, &correct) {
                error = error.max(merge.cost);
                self.apply(pair, merge)
            } else {
                Vec::new()
            };
            if target.reached(self.vertices, self.triangles, error) {
                break;
            }
            for id in pending {
                self.enqueue(id, &correct)
                    .map_err(|e| format!("Update reduction neighborhood: {e}"))?;
            }
        }
        for i in 0..self.faces.len() {
            if target.reached(self.vertices, self.triangles, error) {
                break;
            }
            if !self.faces[i].removed {
                self.remove(FTriangleIndex(i as u32));
            }
        }
        Ok(self.compact(error))
    }
}

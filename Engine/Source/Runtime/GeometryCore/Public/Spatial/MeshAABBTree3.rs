pub struct Node {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub skip: usize,
    pub end: usize,
    pub count: usize,
}

#[derive(Default)]
pub struct TMeshAABBTree3 {
    pub nodes: Vec<Node>,
    pub triangles: Vec<usize>,
}

type Face = [[f32; 3]; 3];

impl Node {
    /// Clip a forward ray against padded slabs, including parallel rays on a boundary.
    fn entry(&self, origin: [f32; 3], ray: [f32; 3], pad: [f32; 3]) -> Option<f32> {
        let (mut near, mut far) = (0_f32, f32::INFINITY);
        for axis in 0..3 {
            let lo = self.min[axis] - origin[axis] - pad[axis];
            let hi = self.max[axis] - origin[axis] + pad[axis];
            if ray[axis] == 0. {
                if lo > 0. || hi < 0. {
                    return None;
                }
            } else {
                let (a, b) = (lo / ray[axis], hi / ray[axis]);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
                if near > far {
                    return None;
                }
            }
        }
        Some(near)
    }
}

impl TMeshAABBTree3 {
    /// Sweep an axis-aligned query box through the stackless hierarchy.
    pub fn sweep(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        extent: [f32; 3],
        mut limit: f32,
        mut visit: impl FnMut(usize) -> f32,
    ) {
        let mut index = 0;
        while let Some(node) = self.nodes.get(index) {
            let pad = std::array::from_fn(|i| {
                extent[i]
                    + 16.
                        * f32::EPSILON
                        * (origin[i].abs() + node.min[i].abs().max(node.max[i].abs()))
            });
            if node.entry(origin, direction, pad).is_none_or(|t| t > limit) {
                index = node.skip;
                continue;
            }
            if node.count != 0 {
                for &id in &self.triangles[node.end - node.count..node.end] {
                    limit = limit.min(visit(id));
                }
            }
            index += 1;
        }
    }

    /// Visit the closer child first and keep source order for coincident surface hits.
    pub fn find_nearest_hit_triangle(
        &self,
        origin: [f32; 3],
        ray: [f32; 3],
        limit: f32,
        intersect: impl FnMut(usize) -> Option<f32>,
    ) -> Option<(usize, f32)> {
        let root = self.nodes.first()?;
        let magnitude = |v: [f32; 3]| v.into_iter().map(f32::abs).fold(0., f32::max);
        let pad =
            16. * f32::EPSILON * (magnitude(origin) + magnitude(root.min).max(magnitude(root.max)));
        let entry = |id: usize| {
            self.nodes
                .get(id)?
                .entry(origin, ray, [pad; 3])
                .map(|t| (id, t))
        };
        self.nearest_by(limit, entry, intersect)
    }

    /// Prune subtrees by point-to-box distance as the nearest triangle shrinks the query sphere.
    pub fn find_nearest_triangle(
        &self,
        point: [f32; 3],
        radius_squared: f32,
        distance_squared: impl FnMut(usize) -> Option<f32>,
    ) -> Option<(usize, f32)> {
        let entry = |index: usize| {
            let node = self.nodes.get(index)?;
            let mut distance = 0.;
            for (i, &value) in point.iter().enumerate() {
                let delta = (node.min[i] - value).max(value - node.max[i]).max(0.);
                distance += delta * delta;
            }
            Some((index, distance))
        };
        self.nearest_by(radius_squared, entry, distance_squared)
    }

    /// Share the bounded near-first traversal between ray and point queries.
    fn nearest_by(
        &self,
        mut limit: f32,
        entry: impl Fn(usize) -> Option<(usize, f32)>,
        mut intersect: impl FnMut(usize) -> Option<f32>,
    ) -> Option<(usize, f32)> {
        // Median splits bound the number of deferred siblings by the index bit width.
        let mut stack = [(0, 0.); usize::BITS as usize];
        stack[0] = entry(0)?;
        let mut len = 1;
        let mut best = usize::MAX;
        while len > 0 {
            len -= 1;
            let (index, distance) = stack[len];
            if distance > limit {
                continue;
            }
            let node = self.nodes.get(index)?;
            if node.count == 0 {
                let left = index + 1;
                let right = self.nodes.get(left)?.skip;
                if right <= left || right >= node.skip {
                    return None;
                }
                let mut children = [entry(left), entry(right)];
                if matches!(children, [Some((_, a)), Some((_, b))] if a < b) {
                    children.swap(0, 1);
                }
                for child in children.into_iter().flatten() {
                    *stack.get_mut(len)? = child;
                    len += 1;
                }
                continue;
            }
            let start = node.end.checked_sub(node.count)?;
            for &id in self.triangles.get(start..node.end)? {
                if let Some(t) = intersect(id)
                    && t.is_finite()
                    && t >= 0.
                    && (t < limit || (t == limit && best != usize::MAX && id < best))
                {
                    best = id;
                    limit = t;
                }
            }
        }
        (best != usize::MAX).then_some((best, limit))
    }

    /// Partition triangle IDs without changing the source topology or corner attribute order.
    pub fn build(faces: &[Face]) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            triangles: (0..faces.len()).collect(),
        };
        if !faces.is_empty() {
            Self::split(faces, &mut tree.nodes, &mut tree.triangles, 0);
        }
        tree
    }

    /// Split the longest centroid axis and thread preorder nodes for stackless traversal.
    fn split(faces: &[Face], nodes: &mut Vec<Node>, indices: &mut [usize], start: usize) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let center = |i: usize, axis: usize| faces[i].iter().map(|p| p[axis] / 3.).sum::<f32>();
        for &i in indices.iter() {
            for axis in 0..3 {
                let x = center(i, axis);
                lo[axis] = lo[axis].min(x);
                hi[axis] = hi[axis].max(x);
                for p in faces[i] {
                    min[axis] = min[axis].min(p[axis]);
                    max[axis] = max[axis].max(p[axis]);
                }
            }
        }
        let mut axis = 0;
        for k in 1..3 {
            if hi[k] - lo[k] > hi[axis] - lo[axis] {
                axis = k;
            }
        }
        let id = nodes.len();
        let count = if indices.len() <= 8 { indices.len() } else { 0 };
        nodes.push(Node {
            min,
            max,
            skip: id + 1,
            end: start + indices.len(),
            count,
        });
        if count == 0 {
            let mid = indices.len() / 2;
            indices.select_nth_unstable_by(mid, |&a, &b| {
                center(a, axis).total_cmp(&center(b, axis)).then(a.cmp(&b))
            });
            let (a, b) = indices.split_at_mut(mid);
            Self::split(faces, nodes, a, start);
            Self::split(faces, nodes, b, start + mid);
            nodes[id].skip = nodes.len();
        }
    }
}

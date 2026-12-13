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

impl TMeshAABBTree3 {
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

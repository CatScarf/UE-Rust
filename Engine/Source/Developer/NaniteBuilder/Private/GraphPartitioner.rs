use crate::cluster::{FCluster, FEdgeIndex, FTriangleIndex};
use smallvec::SmallVec;
use std::array::from_fn;
use std::ops::Range;

struct FGraphData {
    offsets: Vec<i32>,
    adjacent: Vec<i32>,
    costs: Vec<i32>,
}

impl FGraphData {
    /// Allocate the compressed rows for one recursive partition.
    fn new(count: usize, edges: usize) -> Self {
        let mut offsets = Vec::with_capacity(count + 1);
        offsets.push(0);
        Self {
            offsets,
            adjacent: Vec::with_capacity(edges),
            costs: Vec::with_capacity(edges),
        }
    }

    /// Add a weighted neighbor in the current local permutation.
    fn add(&mut self, index: i32, cost: i32) {
        self.adjacent.push(index);
        self.costs.push(cost);
    }

    /// Close a row after its spatial links have been appended.
    fn finish(&mut self) -> Result<(), String> {
        self.offsets.push(
            i32::try_from(self.adjacent.len())
                .map_err(|e| format!("Graph adjacency overflow: {e}"))?,
        );
        Ok(())
    }

    /// Retain only edges whose remapped endpoints stay in this child.
    fn child(&self, permutation: &[usize], range: Range<usize>) -> Result<Self, String> {
        let mut result = Self::new(range.len(), self.adjacent.len() / 2);
        for &old in &permutation[range.clone()] {
            let start = self.offsets[old] as usize;
            let end = self.offsets[old + 1] as usize;
            for i in start..end {
                let new = permutation[self.adjacent[i] as usize];
                if range.contains(&new) {
                    result.add((new - range.start) as i32, self.costs[i]);
                }
            }
            result
                .finish()
                .map_err(|e| format!("Build child graph row {old}: {e}"))?;
        }
        Ok(result)
    }

    /// Request a two-way recursive cut balanced by the number of target partitions.
    fn bisect(&self, min: usize, max: usize) -> Result<Vec<i32>, String> {
        let n = self.offsets.len() - 1;
        let desired = (min + max) / 2;
        let partitions = ((n + desired / 2) / desired).max(2);
        let left = (partitions / 2) as f32 / partitions as f32;
        let weights = [left, 1. - left];
        let imbalance = if partitions >= 128 || max / min > 1 {
            200
        } else {
            1
        };
        let mut labels = vec![0; n];
        metis::Graph::new(1, 2, &self.offsets, &self.adjacent)
            .map_err(|e| format!("Create recursive partition for {n} elements: {e}"))?
            .set_adjwgt(&self.costs)
            .set_tpwgts(&weights)
            .set_option(metis::option::UFactor(imbalance))
            .part_recursive(&mut labels)
            .map_err(|e| format!("Bisect {n} elements: {e}"))?;
        Ok(labels)
    }
}

struct FDisjointSet(Vec<usize>);

impl FDisjointSet {
    /// Compress the path to the representative retained by this island.
    fn find(&mut self, mut v: usize) -> usize {
        while self.0[v] != v {
            self.0[v] = self.0[self.0[v]];
            v = self.0[v];
        }
        v
    }

    /// Join adjacent islands without assigning a new component number.
    fn join(&mut self, a: usize, b: usize) {
        let roots = [self.find(a), self.find(b)];
        self.0[roots[0]] = roots[1];
    }
}

/// Interleave ten low bits into a three-dimensional Morton component.
fn spread(mut x: u32) -> u32 {
    x &= 1023;
    x = (x | (x << 16)) & 0x030000ff;
    x = (x | (x << 8)) & 0x0300f00f;
    x = (x | (x << 4)) & 0x030c30c3;
    (x | (x << 2)) & 0x09249249
}

type FLinks = SmallVec<[FTriangleIndex; 5]>;

struct FLocality {
    centers: Vec<[f32; 3]>,
    islands: Vec<usize>,
    runs: Vec<Range<usize>>,
    materials: Vec<u32>,
}

impl FLocality {
    /// Find the five nearest compatible elements in sixteen Morton steps on either side.
    fn neighbors(&self, order: &[FTriangleIndex], i: usize) -> FLinks {
        let mut result = FLinks::new();
        if self.runs[i].len() >= 128 {
            return result;
        }
        let current = order[i].0 as usize;
        let center = self.centers[current];
        let mut best = [(f32::MAX, None); 5];
        for forward in [false, true] {
            let mut cursor = i;
            for _ in 0..16 {
                if forward {
                    if cursor + 1 == order.len() {
                        break;
                    }
                    cursor += 1;
                } else {
                    if cursor == 0 {
                        break;
                    }
                    cursor -= 1;
                }
                let other = order[cursor].0 as usize;
                if self.islands[current] == self.islands[other]
                    || self.materials[current] != self.materials[other]
                {
                    cursor = if forward {
                        self.runs[cursor].end - 1
                    } else {
                        self.runs[cursor].start
                    };
                    continue;
                }
                let d: [f32; 3] = from_fn(|j| center[j] - self.centers[other][j]);
                let mut entry = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2], Some(order[cursor]));
                for saved in &mut best {
                    if entry.0 < saved.0 {
                        std::mem::swap(saved, &mut entry);
                    }
                }
            }
        }
        result.extend(best.into_iter().filter_map(|(_, id)| id));
        result
    }

    /// Add each undirected locality edge once while retaining insertion order.
    fn links(mut self, order: &[FTriangleIndex]) -> Vec<FLinks> {
        let mut start = 0;
        while start < order.len() {
            let id = self.islands[order[start].0 as usize];
            let mut end = start + 1;
            while end < order.len() && self.islands[order[end].0 as usize] == id {
                end += 1;
            }
            self.runs[start..end].fill(start..end);
            start = end;
        }
        let mut links = vec![FLinks::new(); order.len()];
        for (i, &a) in order.iter().enumerate() {
            for b in self.neighbors(order, i) {
                for (x, y) in [(a, b), (b, a)] {
                    let row = &mut links[x.0 as usize];
                    if !row.contains(&y) {
                        row.push(y);
                    }
                }
            }
        }
        links
    }
}

pub struct FGraphPartitioner {
    min: usize,
    max: usize,
    ranges: Vec<Range<usize>>,
    order: Vec<FTriangleIndex>,
}

impl FGraphPartitioner {
    /// Partition a leaf or parent using weighted physical and locality edges.
    pub fn partition(
        mesh: &FCluster,
        min: u32,
        max: u32,
    ) -> Result<Vec<Vec<FTriangleIndex>>, String> {
        let n = mesh.mesh.triangles.len();
        if min == 0 || min > max || max > 128 || n == 0 || n > i32::MAX as usize {
            return Err(format!(
                "Unsupported graph of {n} triangles for {min}..{max}"
            ));
        }
        let mut builder = Self {
            min: min as usize,
            max: max as usize,
            ranges: Vec::new(),
            order: (0..n as u32).map(FTriangleIndex).collect(),
        };
        let graph = builder
            .build_graph(mesh)
            .map_err(|e| format!("Build weighted triangle graph: {e}"))?;
        builder
            .recurse(0, graph)
            .map_err(|e| format!("Partition {n} triangles: {e}"))?;
        Ok(builder
            .ranges
            .into_iter()
            .map(|r| builder.order[r].to_vec())
            .collect())
    }

    /// Sort triangle centers stably and build links between separate material-compatible islands.
    fn build_graph(&mut self, mesh: &FCluster) -> Result<FGraphData, String> {
        let n = self.order.len();
        let adjacency = mesh.build_adjacency();
        let mut components = FDisjointSet((0..n).collect());
        for edge in 0..3 * n {
            for &neighbor in adjacency.neighbors(FEdgeIndex(edge as u32)) {
                if edge > neighbor.0 as usize {
                    components.join(edge / 3, neighbor.0 as usize / 3);
                }
            }
        }
        let [low, high] = mesh.bounds;
        let extent = (0..3).map(|i| high[i] - low[i]).fold(0f32, f32::max);
        let centers: Vec<[f32; 3]> = mesh
            .mesh
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t
                    .vertices
                    .map(|v| mesh.mesh.vertices[v.0 as usize].position);
                from_fn(|i| (a[i] + b[i] + c[i]) * (1. / 3.))
            })
            .collect();
        let keys: Vec<_> = centers
            .iter()
            .map(|p| {
                let code: [u32; 3] = from_fn(|i| spread(((p[i] - low[i]) / extent * 1023.) as u32));
                code[0] | (code[1] << 1) | (code[2] << 2)
            })
            .collect();
        self.order.sort_by_key(|t| keys[t.0 as usize]);
        let locality = FLocality {
            centers,
            islands: (0..n).map(|i| components.find(i)).collect(),
            runs: vec![0..0; n],
            materials: mesh.mesh.triangles.iter().map(|t| t.material).collect(),
        };
        let links = locality.links(&self.order);
        let mut sorted = vec![0; n];
        for (slot, id) in self.order.iter().enumerate() {
            sorted[id.0 as usize] = slot as i32;
        }
        let mut graph = FGraphData::new(n, 3 * n);
        for &id in &self.order {
            for k in 0..3 {
                for &other in adjacency.neighbors(FEdgeIndex(3 * id.0 + k)) {
                    graph.add(sorted[other.0 as usize / 3], 4 * 65);
                }
            }
            for link in links[id.0 as usize].iter().rev() {
                graph.add(sorted[link.0 as usize], 1);
            }
            graph
                .finish()
                .map_err(|e| format!("Complete row for triangle {id:?}: {e}"))?;
        }
        Ok(graph)
    }

    /// Reorder opposite labels in place and retain the involution for both child graphs.
    fn recurse(&mut self, offset: usize, graph: FGraphData) -> Result<(), String> {
        let n = graph.offsets.len() - 1;
        if n <= self.max {
            self.ranges.push(offset..offset + n);
            return Ok(());
        }
        let labels = graph
            .bisect(self.min, self.max)
            .map_err(|e| format!("Partition at {offset}: {e}"))?;
        let mut swapped: Vec<_> = (0..n).collect();
        let mut first = 0;
        let mut end = n;
        while first < end {
            while first < end && labels[first] == 0 {
                first += 1;
            }
            while first < end && labels[end - 1] == 1 {
                end -= 1;
            }
            if first < end {
                end -= 1;
                self.order.swap(offset + first, offset + end);
                swapped.swap(first, end);
                first += 1;
            }
        }
        if first == 0 || first == n {
            return Err(format!("Empty partition in {n} elements at {offset}"));
        }
        for range in [0..first, first..n] {
            let start = offset + range.start;
            if range.len() <= self.max {
                self.ranges.push(start..offset + range.end);
            } else {
                let child = graph
                    .child(&swapped, range)
                    .map_err(|e| format!("Remap graph at {start}: {e}"))?;
                self.recurse(start, child)
                    .map_err(|e| format!("Split child at {start}: {e}"))?;
            }
        }
        Ok(())
    }
}

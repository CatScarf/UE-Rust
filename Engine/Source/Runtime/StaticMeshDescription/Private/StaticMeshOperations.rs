use mesh_description::FMeshDescription;
use std::collections::{BTreeSet, HashMap};

type Vector = [f32; 3];

/// Connect triangle corners only across soft edges incident to the same vertex.
struct SmoothingGroups {
    parents: Vec<usize>,
    sizes: Vec<usize>,
}

impl SmoothingGroups {
    /// Assign one independent set to every corner before visiting shared edges.
    fn new(count: usize) -> Self {
        Self {
            parents: (0..count).collect(),
            sizes: vec![1; count],
        }
    }

    /// Shorten the search path while locating the representative corner.
    fn root(&mut self, mut index: usize) -> usize {
        while self.parents[index] != index {
            self.parents[index] = self.parents[self.parents[index]];
            index = self.parents[index];
        }
        index
    }

    /// Merge the smaller smoothing island into its neighbor.
    fn connect(&mut self, left: usize, right: usize) {
        let mut a = self.root(left);
        let mut b = self.root(right);
        if a == b {
            return;
        }
        if self.sizes[a] < self.sizes[b] {
            std::mem::swap(&mut a, &mut b)
        }
        self.parents[b] = a;
        self.sizes[a] += self.sizes[b];
    }

    /// Match edge endpoints in vertex order even when adjacent windings differ.
    fn build(mesh: &FMeshDescription, hard: &BTreeSet<[usize; 2]>) -> Self {
        let mut sets = Self::new(mesh.triangles.len() * 3);
        let mut edges = HashMap::<[usize; 2], [usize; 2]>::new();
        for (face, vertices) in mesh.triangles.iter().enumerate() {
            for i in 0..3 {
                let j = (i + 1) % 3;
                let mut ids = [vertices[i], vertices[j]];
                let mut corners = [3 * face + i, 3 * face + j];
                if ids[0] > ids[1] {
                    ids.swap(0, 1);
                    corners.swap(0, 1)
                }
                if ids[0] == ids[1] || hard.contains(&ids) {
                    continue;
                }
                let first = *edges.entry(ids).or_insert(corners);
                if first != corners {
                    sets.connect(first[0], corners[0]);
                    sets.connect(first[1], corners[1]);
                }
            }
        }
        sets
    }
}

pub struct FStaticMeshOperations;
impl FStaticMeshOperations {
    /// Compute an edge in local mesh coordinates.
    fn delta(a: Vector, b: Vector) -> Vector {
        std::array::from_fn(|i| a[i] - b[i])
    }

    /// Project one vector onto another without changing their lengths.
    fn dot(a: Vector, b: Vector) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// Leave degenerate contributions at zero for the final vertex fallback.
    fn unit(v: Vector) -> Vector {
        let square = Self::dot(v, v);
        if square > 1e-16 {
            let inv = square.sqrt().recip();
            v.map(|x| x * inv)
        } else {
            [0.; 3]
        }
    }

    /// Use the clockwise face orientation and optional area times corner angle weighting.
    fn contributions(points: [Vector; 3], weighted: bool) -> [Vector; 3] {
        let a = Self::delta(points[2], points[0]);
        let b = Self::delta(points[1], points[0]);
        let cross = std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            a[j] * b[k] - a[k] * b[j]
        });
        if !weighted {
            return [Self::unit(cross); 3];
        }
        std::array::from_fn(|i| {
            let edge = |k| Self::unit(Self::delta(points[k], points[i]));
            let cosine = Self::dot(edge((i + 1) % 3), edge((i + 2) % 3));
            let weight = 0.5 * cosine.clamp(-1., 1.).acos();
            cross.map(|v| v * weight)
        })
    }

    /// Accumulate one normal per smoothing island without splitting at UV seams.
    pub fn recompute_normals(
        mesh: &mut FMeshDescription,
        hard: &BTreeSet<[usize; 2]>,
        weighted: bool,
    ) -> Result<(), String> {
        let mut groups = SmoothingGroups::build(mesh, hard);
        let mut sums = vec![[0.; 3]; mesh.triangles.len() * 3];
        for (face, indices) in mesh.triangles.iter().enumerate() {
            if indices.iter().any(|&v| v >= mesh.positions.len()) {
                return Err(format!(
                    "Missing vertex for face {face} with indices {indices:?}"
                ));
            }
            let points = indices.map(|v| mesh.positions[v]);
            for (i, value) in Self::contributions(points, weighted)
                .into_iter()
                .enumerate()
            {
                let sum = &mut sums[groups.root(3 * face + i)];
                for (channel, term) in sum.iter_mut().zip(value) {
                    *channel += term;
                }
            }
        }
        for (i, v) in sums.iter_mut().enumerate() {
            if groups.parents[i] == i {
                *v = Self::unit(*v)
            }
        }
        mesh.normals.resize(mesh.triangles.len(), [[0.; 3]; 3]);
        for (corner, normal) in mesh.normals.as_flattened_mut().iter_mut().enumerate() {
            *normal = sums[groups.root(corner)];
        }
        Ok(())
    }
}

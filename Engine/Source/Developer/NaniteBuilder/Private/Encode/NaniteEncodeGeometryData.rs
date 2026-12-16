#[path = "../Cluster.rs"]
pub mod cluster;
#[path = "../ClusterDAG.rs"]
pub mod cluster_dag;
#[path = "NaniteEncode.rs"]
mod encode;
#[path = "../GraphPartitioner.rs"]
pub mod graph_partitioner;
#[path = "../NaniteBuilder.rs"]
pub mod nanite_builder;
pub use encode::FPositionGrid;
use rayon::prelude::*;

/// Local octahedral coordinates share the same precision in both dimensions.
#[derive(Clone, Copy)]
pub struct FNormalEncoding {
    bits: u32,
    mask: u32,
    step: f32,
}

impl FNormalEncoding {
    /// Resolve automatic precision and the maximum representable cluster precision.
    pub fn new(requested: i32) -> Self {
        let bits = if requested < 0 {
            8
        } else {
            requested.min(15) as u32
        };
        let mask = (1u32 << bits) - 1;
        Self {
            bits,
            mask,
            step: 2. / mask.max(1) as f32,
        }
    }

    /// Fold the lower hemisphere around the diagonals of the unit octahedron.
    fn project([x, y, z]: [f32; 3]) -> [f32; 2] {
        let sum = x.abs() + y.abs() + z.abs();
        let p = [x / sum, y / sum];
        if z >= 0. {
            return p;
        }
        [0, 1].map(|i| {
            let magnitude = 1. - p[1 - i].abs();
            if p[i] < 0. { -magnitude } else { magnitude }
        })
    }

    /// Unfold a lattice point and recover the unit-length vertex normal.
    fn direction(self, x: u32, y: u32) -> [f32; 3] {
        let [a, b] = [x, y].map(|c| c as f32 * self.step - 1.);
        let z = 1. - a.abs() - b.abs();
        let fold = (-z).clamp(0., 1.);
        let unfold = |v: f32| if v < 0. { v + fold } else { v - fold };
        let v = [unfold(a), unfold(b), z];
        let inverse = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().recip();
        v.map(|n| n * inverse)
    }

    /// Score the four adjacent lattice points with the builder's two-bit lane tie break.
    pub fn pack(self, n: [f32; 3]) -> u32 {
        let half = self.mask as f32 * 0.5;
        let [x, y] = Self::project(n).map(|v| (v * half + half) as u32);
        let mut best = 0;
        for lane in 0..4 {
            let d = self.direction(x + (lane & 1), y + (lane >> 1));
            let dot = n[0] * d[0] + (n[1] * d[1] + n[2] * d[2]);
            let score = dot.max(0.).to_bits() & !3;
            best = best.max(score | lane);
        }
        let a = (x + (best & 1)).min(self.mask);
        let b = (y + ((best >> 1) & 1)).min(self.mask);
        a | (b << self.bits)
    }

    /// Read the two bit fields before rotating into the instance's world frame.
    pub fn unpack(self, word: u32) -> [f32; 3] {
        self.direction(word & self.mask, (word >> self.bits) & self.mask)
    }

    /// Preserve missing-normal sentinels for the vertex factory's geometric fallback.
    pub fn build(self, triangles: &mut [[[f32; 3]; 3]]) {
        if self.bits == 0 {
            return;
        }
        let encode = |n: &mut [f32; 3]| {
            if *n != [0.; 3] {
                *n = self.unpack(self.pack(*n));
            }
        };
        let normals = triangles.as_flattened_mut();
        if normals.len() >= 16384 {
            normals.par_iter_mut().with_min_len(4096).for_each(encode);
        } else {
            normals.iter_mut().for_each(encode);
        }
    }
}

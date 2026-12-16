/// Simplex vertex index set with up to four vertices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FSimplex {
    pub num_verts: usize,
    pub idxs: [i32; 4],
}

impl FSimplex {
    /// Construct a simplex from up to four vertex indices.
    pub fn new(indices: &[i32]) -> Result<Self, String> {
        if indices.len() > 4 {
            return Err(format!("Simplex cannot hold {} vertices", indices.len()));
        }
        let mut simplex = Self {
            num_verts: indices.len(),
            idxs: [0; 4],
        };
        for (destination, source) in simplex.idxs.iter_mut().zip(indices) {
            *destination = *source;
        }
        Ok(simplex)
    }

    /// Return one stored simplex vertex index.
    pub fn get(&self, index: usize) -> Result<i32, String> {
        if index >= self.num_verts {
            return Err(format!("Simplex index {index} is out of range"));
        }
        self.idxs
            .get(index)
            .copied()
            .ok_or_else(|| format!("Simplex index {index} is out of range"))
    }

    /// Clear the simplex vertex count.
    pub fn reset(&mut self) {
        self.num_verts = 0;
        self.idxs = [0; 4];
    }
}

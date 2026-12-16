/// Sentinel invalid index constant matching UE 6 IndexConstants::InvalidID.
pub const INVALID_ID: i32 = -1;

/// Triangle / edge index pair matching UE 6 FIndex2i.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FIndex2i {
    pub a: i32,
    pub b: i32,
}

impl FIndex2i {
    /// Construct a pair of integer indices.
    pub const fn new(a: i32, b: i32) -> Self {
        Self { a, b }
    }

    /// Construct an invalid `(-1, -1)` index pair.
    pub const fn invalid() -> Self {
        Self {
            a: INVALID_ID,
            b: INVALID_ID,
        }
    }

    /// Return the other endpoint if `v` matches `a` or `b`, else `INVALID_ID`.
    pub const fn other(self, v: i32) -> i32 {
        if self.a == v {
            self.b
        } else if self.b == v {
            self.a
        } else {
            INVALID_ID
        }
    }

    /// Return a canonically ordered copy `(min(a,b), max(a,b))`.
    pub const fn sorted(self) -> Self {
        if self.a <= self.b {
            self
        } else {
            Self {
                a: self.b,
                b: self.a,
            }
        }
    }
}

/// Triangle vertex/edge triple matching UE 6 FIndex3i.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FIndex3i {
    pub a: i32,
    pub b: i32,
    pub c: i32,
}

impl FIndex3i {
    /// Construct a triple of integer indices.
    pub const fn new(a: i32, b: i32, c: i32) -> Self {
        Self { a, b, c }
    }

    /// Construct an invalid `(-1, -1, -1)` index triple.
    pub const fn invalid() -> Self {
        Self {
            a: INVALID_ID,
            b: INVALID_ID,
            c: INVALID_ID,
        }
    }

    /// Return component at index `0..=2`.
    pub const fn get(self, idx: usize) -> i32 {
        match idx {
            0 => self.a,
            1 => self.b,
            _ => self.c,
        }
    }

    /// Return true when `v` is one of `(a, b, c)`.
    pub const fn contains(self, v: i32) -> bool {
        self.a == v || self.b == v || self.c == v
    }

    /// Return the slot `0..=2` matching `v`, or `INVALID_ID`.
    pub const fn index_of(self, v: i32) -> i32 {
        if self.a == v {
            0
        } else if self.b == v {
            1
        } else if self.c == v {
            2
        } else {
            INVALID_ID
        }
    }
}

/// Find the edge index `0..=2` inside triangle `tri` connecting vertices `v0` and `v1`, matching UE 6 IndexUtil::FindEdgeIndexInTri.
pub fn find_edge_index_in_tri(v0: i32, v1: i32, tri: FIndex3i) -> i32 {
    if tri.a == v0 {
        if tri.b == v1 {
            return 0;
        }
        if tri.c == v1 {
            return 2;
        }
    } else if tri.b == v0 {
        if tri.c == v1 {
            return 1;
        }
        if tri.a == v1 {
            return 0;
        }
    } else if tri.c == v0 {
        if tri.a == v1 {
            return 2;
        }
        if tri.b == v1 {
            return 1;
        }
    }
    INVALID_ID
}

/// Find the directed orientation (`+1` forward, `-1` reversed, `0` absent) of edge `(v0, v1)` in `tri`.
pub fn find_tri_ordered_edge(v0: i32, v1: i32, tri: FIndex3i) -> i32 {
    if (tri.a == v0 && tri.b == v1) || (tri.b == v0 && tri.c == v1) || (tri.c == v0 && tri.a == v1)
    {
        1
    } else if (tri.b == v0 && tri.a == v1)
        || (tri.c == v0 && tri.b == v1)
        || (tri.a == v0 && tri.c == v1)
    {
        -1
    } else {
        0
    }
}

/// Return the third vertex of triangle `tri` opposite edge `(v0, v1)`, or `INVALID_ID`.
pub fn find_tri_other_vtx(v0: i32, v1: i32, tri: FIndex3i) -> i32 {
    for i in 0..3 {
        let v = tri.get(i);
        if v != v0 && v != v1 {
            return v;
        }
    }
    INVALID_ID
}

/// Rotate triangle indices so `min_v` is first while preserving winding order.
pub fn orient_tri_edge_and_find_other_vtx(v0: &mut i32, v1: &mut i32, tri: FIndex3i) -> i32 {
    let other = find_tri_other_vtx(*v0, *v1, tri);
    if find_tri_ordered_edge(*v0, *v1, tri) < 0 {
        std::mem::swap(v0, v1);
    }
    other
}

use crate::index_util::{FIndex3i, INVALID_ID};

/// Per-triangle split-element overlay matching UE 6 TDynamicMeshOverlay<f32, N>.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TDynamicMeshOverlay<const N: usize> {
    pub elements: Vec<[f32; N]>,
    pub element_valid: Vec<bool>,
    pub parent_vertices: Vec<i32>,
    pub element_triangles: Vec<FIndex3i>,
}

impl<const N: usize> TDynamicMeshOverlay<N> {
    /// Return the total number of live elements.
    pub fn element_count(&self) -> usize {
        self.element_valid.iter().filter(|&&v| v).count()
    }

    /// Return true when `eid` is a live overlay element.
    pub fn is_element(&self, eid: i32) -> bool {
        eid >= 0
            && self
                .element_valid
                .get(eid as usize)
                .copied()
                .unwrap_or(false)
    }

    /// Append a new overlay element value and return its element ID.
    pub fn append_element(&mut self, value: [f32; N]) -> i32 {
        let eid = self.elements.len() as i32;
        self.elements.push(value);
        self.element_valid.push(true);
        self.parent_vertices.push(INVALID_ID);
        eid
    }

    /// Read the value of live element `eid`.
    pub fn get_element(&self, eid: i32) -> Option<[f32; N]> {
        self.is_element(eid).then(|| self.elements[eid as usize])
    }

    /// Update the value of live element `eid`.
    pub fn set_element(&mut self, eid: i32, value: [f32; N]) {
        if self.is_element(eid) {
            self.elements[eid as usize] = value;
        }
    }

    /// Bind triangle `tid` to element triple `elem_tri` and update parent vertex associations.
    pub fn set_triangle(&mut self, tid: i32, elem_tri: FIndex3i, parent_tri: FIndex3i) {
        if tid < 0 {
            return;
        }
        let idx = tid as usize;
        if idx >= self.element_triangles.len() {
            self.element_triangles.resize(idx + 1, FIndex3i::invalid());
        }
        self.element_triangles[idx] = elem_tri;
        for (e, v) in [
            (elem_tri.a, parent_tri.a),
            (elem_tri.b, parent_tri.b),
            (elem_tri.c, parent_tri.c),
        ] {
            if self.is_element(e) {
                self.parent_vertices[e as usize] = v;
            }
        }
    }

    /// Return the element triple bound to `tid`, or `FIndex3i::invalid()`.
    pub fn get_triangle(&self, tid: i32) -> FIndex3i {
        if tid < 0 {
            return FIndex3i::invalid();
        }
        self.element_triangles
            .get(tid as usize)
            .copied()
            .unwrap_or_else(FIndex3i::invalid)
    }

    /// Return true when triangle `tid` has valid overlay elements assigned.
    pub fn is_set_triangle(&self, tid: i32) -> bool {
        self.get_triangle(tid).a != INVALID_ID
    }

    /// Clear all elements and triangle bindings.
    pub fn clear_elements(&mut self) {
        self.elements.clear();
        self.element_valid.clear();
        self.parent_vertices.clear();
        self.element_triangles.clear();
    }
}

pub type FDynamicMeshUVOverlay = TDynamicMeshOverlay<2>;
pub type FDynamicMeshNormalOverlay = TDynamicMeshOverlay<3>;
pub type FDynamicMeshColorOverlay = TDynamicMeshOverlay<4>;

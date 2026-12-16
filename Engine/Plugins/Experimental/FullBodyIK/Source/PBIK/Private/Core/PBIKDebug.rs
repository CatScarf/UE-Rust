use super::FPBIKSolver;

/// Component-space line segment emitted by the PBIK solver debug drawer.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FDebugLine {
    pub a: [f64; 3],
    pub b: [f64; 3],
}

impl FDebugLine {
    /// Construct a debug line segment between two component-space points.
    pub fn new(a: [f64; 3], b: [f64; 3]) -> Self {
        Self { a, b }
    }

    /// Compute the Euclidean length of this debug line segment.
    pub fn length(&self) -> f64 {
        let dx = self.b[0] - self.a[0];
        let dy = self.b[1] - self.a[1];
        let dz = self.b[2] - self.a[2];
        dx.hypot(dy).hypot(dz)
    }
}

/// Debug draw adapter bound to an active PBIK solver instance.
pub struct FDebugDraw<'a> {
    pub solver: &'a FPBIKSolver,
}

impl<'a> FDebugDraw<'a> {
    /// Bind a debug drawer to an existing PBIK solver.
    pub fn new(solver: &'a FPBIKSolver) -> Self {
        Self { solver }
    }

    /// Emit component-space line segments connecting each solved joint pair and pin goal.
    pub fn get_debug_lines_for_bodies(&self, out_lines: &mut Vec<FDebugLine>) {
        self.solver.collect_debug_lines(out_lines);
    }
}

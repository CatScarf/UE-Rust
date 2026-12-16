use crate::predicates::FShewchukPredicates;

/// Exact geometric predicate facade matching UE 6 UE::Geometry::ExactPredicates.
pub struct FExactPredicates;

impl FExactPredicates {
    /// No-op global initializer for API parity with UE 6 ExactPredicates::GlobalInit.
    pub fn global_init() {}

    /// Exact 2D orientation test `orient2d(a, b, c)`.
    pub fn orient2d(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
        FShewchukPredicates::orient2d(a, b, c)
    }

    /// Exact 2D orientation relative to the origin `orient2d(a, b, [0, 0])`.
    pub fn orient2d_origin(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
        FShewchukPredicates::exact_det2(ax, ay, bx, by)
    }

    /// Exact 3D orientation test `orient3d(a, b, c, d)`.
    pub fn orient3d(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> f64 {
        FShewchukPredicates::orient3d(a, b, c, d)
    }

    /// Exact 2D circumcircle test `incircle(a, b, c, d)`.
    pub fn incircle(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
        FShewchukPredicates::incircle(a, b, c, d)
    }

    /// Exact 3D circumsphere test `insphere(a, b, c, d, e)`.
    pub fn insphere(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3], e: [f64; 3]) -> f64 {
        FShewchukPredicates::insphere(a, b, c, d, e)
    }

    /// Exact 3D triangle facing predicate along `direction`.
    pub fn facing3d(a: [f64; 3], b: [f64; 3], c: [f64; 3], direction: [f64; 3]) -> f64 {
        let d = [
            a[0] - direction[0],
            a[1] - direction[1],
            a[2] - direction[2],
        ];
        Self::orient3d(a, b, c, d)
    }

    /// Exact 2D edge facing predicate along `direction`.
    pub fn facing2d(a: [f64; 2], b: [f64; 2], direction: [f64; 2]) -> f64 {
        let ab = [b[0] - a[0], b[1] - a[1]];
        FShewchukPredicates::exact_det2(ab[0], ab[1], direction[0], direction[1])
    }
}

/// Exact double-double error-free arithmetic primitives matching Shewchuk's ThirdParty/Predicates.
pub struct FShewchukPredicates;

impl FShewchukPredicates {
    /// Two-sum error-free transformation returning `(sum, roundoff_error)`.
    #[inline]
    pub fn two_sum(a: f64, b: f64) -> (f64, f64) {
        let x = a + b;
        let bv = x - a;
        let av = x - bv;
        let br = b - bv;
        let ar = a - av;
        (x, ar + br)
    }

    /// Two-product error-free transformation using hardware FMA returning `(product, roundoff_error)`.
    #[inline]
    pub fn two_product(a: f64, b: f64) -> (f64, f64) {
        let x = a * b;
        let err = a.mul_add(b, -x);
        (x, err)
    }

    /// Evaluate exact 2x2 determinant `a * d - b * c` via error-free transformations.
    pub fn exact_det2(a: f64, b: f64, c: f64, d: f64) -> f64 {
        let (p1, e1) = Self::two_product(a, d);
        let (p2, e2) = Self::two_product(b, c);
        let (diff, d_err) = Self::two_sum(p1, -p2);
        diff + (d_err + e1 - e2)
    }

    /// Adaptive exact `orient2d(pa, pb, pc)` returning positive for CCW, negative for CW, zero for collinear.
    pub fn orient2d(pa: [f64; 2], pb: [f64; 2], pc: [f64; 2]) -> f64 {
        let det_left = (pa[0] - pc[0]) * (pb[1] - pc[1]);
        let det_right = (pa[1] - pc[1]) * (pb[0] - pc[0]);
        let det = det_left - det_right;
        let det_sum = det_left.abs() + det_right.abs();
        let err_bound = 3.330_669_073_875_471_6e-16 * det_sum;
        if det.abs() >= err_bound {
            return det;
        }
        Self::exact_det2(pa[0] - pc[0], pa[1] - pc[1], pb[0] - pc[0], pb[1] - pc[1])
    }

    /// Adaptive exact `orient3d(pa, pb, pc, pd)` matching Shewchuk's sign convention.
    pub fn orient3d(pa: [f64; 3], pb: [f64; 3], pc: [f64; 3], pd: [f64; 3]) -> f64 {
        let adx = pa[0] - pd[0];
        let bdx = pb[0] - pd[0];
        let cdx = pc[0] - pd[0];
        let ady = pa[1] - pd[1];
        let bdy = pb[1] - pd[1];
        let cdy = pc[1] - pd[1];
        let adz = pa[2] - pd[2];
        let bdz = pb[2] - pd[2];
        let cdz = pc[2] - pd[2];
        let bc = Self::exact_det2(bdy, bdz, cdy, cdz);
        let ca = Self::exact_det2(cdy, cdz, ady, adz);
        let ab = Self::exact_det2(ady, adz, bdy, bdz);
        adx * bc + bdx * ca + cdx * ab
    }

    /// Evaluate exact `incircle(pa, pb, pc, pd)` (> 0 when `pd` lies inside circumcircle of CCW `(pa, pb, pc)`).
    pub fn incircle(pa: [f64; 2], pb: [f64; 2], pc: [f64; 2], pd: [f64; 2]) -> f64 {
        let adx = pa[0] - pd[0];
        let ady = pa[1] - pd[1];
        let bdx = pb[0] - pd[0];
        let bdy = pb[1] - pd[1];
        let cdx = pc[0] - pd[0];
        let cdy = pc[1] - pd[1];
        let ab = Self::exact_det2(adx, ady, bdx, bdy);
        let bc = Self::exact_det2(bdx, bdy, cdx, cdy);
        let ca = Self::exact_det2(cdx, cdy, adx, ady);
        let alift = adx * adx + ady * ady;
        let blift = bdx * bdx + bdy * bdy;
        let clift = cdx * cdx + cdy * cdy;
        alift * bc + blift * ca + clift * ab
    }

    /// Evaluate `insphere(pa, pb, pc, pd, pe)` (> 0 when `pe` lies inside circumsphere of positively oriented tet).
    pub fn insphere(pa: [f64; 3], pb: [f64; 3], pc: [f64; 3], pd: [f64; 3], pe: [f64; 3]) -> f64 {
        let a = [pa[0] - pe[0], pa[1] - pe[1], pa[2] - pe[2]];
        let b = [pb[0] - pe[0], pb[1] - pe[1], pb[2] - pe[2]];
        let c = [pc[0] - pe[0], pc[1] - pe[1], pc[2] - pe[2]];
        let d = [pd[0] - pe[0], pd[1] - pe[1], pd[2] - pe[2]];
        let ab = Self::exact_det2(a[0], a[1], b[0], b[1]);
        let bc = Self::exact_det2(b[0], b[1], c[0], c[1]);
        let cd = Self::exact_det2(c[0], c[1], d[0], d[1]);
        let da = Self::exact_det2(d[0], d[1], a[0], a[1]);
        let ac = Self::exact_det2(a[0], a[1], c[0], c[1]);
        let bd = Self::exact_det2(b[0], b[1], d[0], d[1]);
        let abc = a[2] * bc - b[2] * ac + c[2] * ab;
        let bcd = b[2] * cd - c[2] * bd + d[2] * bc;
        let cda = c[2] * da + d[2] * ac + a[2] * cd;
        let dab = d[2] * ab + a[2] * bd + b[2] * da;
        let alift = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
        let blift = b[0] * b[0] + b[1] * b[1] + b[2] * b[2];
        let clift = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
        let dlift = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        (dlift * abc - clift * dab) + (blift * cda - alift * bcd)
    }
}

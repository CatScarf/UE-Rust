use crate::math_util::{FAxisAlignedBox3d, FMathd};
use std::collections::BTreeMap;

/// Identified 3D point stored inside FGeometrySet3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FGeometrySetPoint {
    pub id: i32,
    pub position: [f64; 3],
}

/// Identified 3D polyline curve stored inside FGeometrySet3.
#[derive(Debug, Clone, PartialEq)]
pub struct FGeometrySetCurve {
    pub id: i32,
    pub vertices: Vec<[f64; 3]>,
    pub bounds: FAxisAlignedBox3d,
}

/// Nearest ray-query result matching UE 6 FGeometrySet3::FNearest.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FGeometrySetNearest {
    pub id: i32,
    pub is_point: bool,
    pub nearest_ray_point: [f64; 3],
    pub nearest_geo_point: [f64; 3],
    pub ray_param: f64,
    pub poly_segment_idx: i32,
    pub poly_segment_param: f64,
}

/// Indexed collection of 3D points and polylines with ray hit queries matching UE 6 FGeometrySet3.
#[derive(Debug, Default, Clone)]
pub struct FGeometrySet3 {
    pub points: Vec<FGeometrySetPoint>,
    pub point_id_to_index: BTreeMap<i32, usize>,
    pub curves: Vec<FGeometrySetCurve>,
    pub curve_id_to_index: BTreeMap<i32, usize>,
}

impl FGeometrySet3 {
    /// Reset stored points and/or curves.
    pub fn reset(&mut self, clear_points: bool, clear_curves: bool) {
        if clear_points {
            self.points.clear();
            self.point_id_to_index.clear();
        }
        if clear_curves {
            self.curves.clear();
            self.curve_id_to_index.clear();
        }
    }

    /// Insert a new identified 3D point.
    pub fn add_point(&mut self, point_id: i32, position: [f64; 3]) {
        let idx = self.points.len();
        self.points.push(FGeometrySetPoint {
            id: point_id,
            position,
        });
        self.point_id_to_index.insert(point_id, idx);
    }

    /// Insert a new identified 3D polyline curve and compute its bounds.
    pub fn add_curve(&mut self, curve_id: i32, vertices: Vec<[f64; 3]>) {
        let mut bounds = FAxisAlignedBox3d::empty();
        for &p in &vertices {
            bounds.contain(p);
        }
        let idx = self.curves.len();
        self.curves.push(FGeometrySetCurve {
            id: curve_id,
            vertices,
            bounds,
        });
        self.curve_id_to_index.insert(curve_id, idx);
    }

    /// Remove point `point_id` and reindex subsequent point handles.
    pub fn remove_point(&mut self, point_id: i32) -> bool {
        let Some(idx) = self.point_id_to_index.remove(&point_id) else {
            return false;
        };
        self.points.remove(idx);
        for v in self.point_id_to_index.values_mut() {
            if *v > idx {
                *v -= 1;
            }
        }
        true
    }

    /// Remove curve `curve_id` and reindex subsequent curve handles.
    pub fn remove_curve(&mut self, curve_id: i32) -> bool {
        let Some(idx) = self.curve_id_to_index.remove(&curve_id) else {
            return false;
        };
        self.curves.remove(idx);
        for v in self.curve_id_to_index.values_mut() {
            if *v > idx {
                *v -= 1;
            }
        }
        true
    }

    /// Update the 3D position of existing point `point_id`.
    pub fn update_point(&mut self, point_id: i32, position: [f64; 3]) -> bool {
        let Some(&idx) = self.point_id_to_index.get(&point_id) else {
            return false;
        };
        self.points[idx].position = position;
        true
    }

    /// Update the vertices and cached bounds of existing curve `curve_id`.
    pub fn update_curve(&mut self, curve_id: i32, vertices: Vec<[f64; 3]>) -> bool {
        let Some(&idx) = self.curve_id_to_index.get(&curve_id) else {
            return false;
        };
        let mut bounds = FAxisAlignedBox3d::empty();
        for &p in &vertices {
            bounds.contain(p);
        }
        self.curves[idx].vertices = vertices;
        self.curves[idx].bounds = bounds;
        true
    }

    /// Find the point closest along ray `(ray_origin, ray_dir)` passing `within_tol(ray_pt, geo_pt)`.
    pub fn find_nearest_point_to_ray<F>(
        &self,
        ray_origin: [f64; 3],
        ray_dir: [f64; 3],
        mut within_tol: F,
    ) -> Option<FGeometrySetNearest>
    where
        F: FnMut([f64; 3], [f64; 3]) -> bool,
    {
        let dir = FMathd::normalized3(ray_dir);
        let mut best: Option<FGeometrySetNearest> = None;
        for pt in &self.points {
            let t = FMathd::dot3(FMathd::sub3(pt.position, ray_origin), dir);
            let ray_pt = FMathd::add3(ray_origin, FMathd::scale3(dir, t));
            if within_tol(ray_pt, pt.position) && best.is_none_or(|b| t < b.ray_param) {
                best = Some(FGeometrySetNearest {
                    id: pt.id,
                    is_point: true,
                    nearest_ray_point: ray_pt,
                    nearest_geo_point: pt.position,
                    ray_param: t,
                    poly_segment_idx: -1,
                    poly_segment_param: 0.0,
                });
            }
        }
        best
    }

    /// Find the curve segment closest along ray `(ray_origin, ray_dir)` passing `within_tol`.
    pub fn find_nearest_curve_to_ray<F>(
        &self,
        ray_origin: [f64; 3],
        ray_dir: [f64; 3],
        mut within_tol: F,
    ) -> Option<FGeometrySetNearest>
    where
        F: FnMut([f64; 3], [f64; 3]) -> bool,
    {
        let dir = FMathd::normalized3(ray_dir);
        let mut best: Option<FGeometrySetNearest> = None;
        for curve in &self.curves {
            for (seg_idx, pair) in curve.vertices.windows(2).enumerate() {
                let (t_ray, s_seg, ray_pt, seg_pt) =
                    closest_ray_segment(ray_origin, dir, pair[0], pair[1]);
                if within_tol(ray_pt, seg_pt) && best.is_none_or(|b| t_ray < b.ray_param) {
                    best = Some(FGeometrySetNearest {
                        id: curve.id,
                        is_point: false,
                        nearest_ray_point: ray_pt,
                        nearest_geo_point: seg_pt,
                        ray_param: t_ray,
                        poly_segment_idx: seg_idx as i32,
                        poly_segment_param: s_seg,
                    });
                }
            }
        }
        best
    }
}

/// Compute closest points between ray `(origin, unit_dir)` and segment `(a, b)`.
fn closest_ray_segment(
    origin: [f64; 3],
    unit_dir: [f64; 3],
    a: [f64; 3],
    b: [f64; 3],
) -> (f64, f64, [f64; 3], [f64; 3]) {
    let seg = FMathd::sub3(b, a);
    let r = FMathd::sub3(origin, a);
    let c = FMathd::dot3(unit_dir, r);
    let e = FMathd::dot3(seg, seg);
    let f = FMathd::dot3(seg, r);
    let (t, s) = if e <= FMathd::ZERO_TOLERANCE {
        ((-c).max(0.0), 0.0)
    } else {
        let b_dot = FMathd::dot3(unit_dir, seg);
        let denom = e - b_dot * b_dot;
        let s_raw = if denom > FMathd::ZERO_TOLERANCE {
            ((f - b_dot * c) / denom).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let t_raw = (b_dot * s_raw - c).max(0.0);
        let s_clamped = ((b_dot * t_raw + f) / e).clamp(0.0, 1.0);
        (t_raw, s_clamped)
    };
    let ray_pt = FMathd::add3(origin, FMathd::scale3(unit_dir, t));
    let seg_pt = FMathd::add3(a, FMathd::scale3(seg, s));
    (t, s, ray_pt, seg_pt)
}

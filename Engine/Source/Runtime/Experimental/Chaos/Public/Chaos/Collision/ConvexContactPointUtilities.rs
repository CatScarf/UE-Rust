use ue_core::transform::FVector;

use crate::FCapsule;

/// Project a triangle onto an axis and return min, max and vertex indices.
pub fn project_triangle_onto_axis(
    triangle: &[FVector; 3],
    axis_normal: FVector,
    axis_origin: FVector,
) -> (f64, f64, usize, usize) {
    let mut minimum = f64::INFINITY;
    let mut maximum = f64::NEG_INFINITY;
    let mut minimum_index = 0;
    let mut maximum_index = 0;
    for (index, vertex) in triangle.iter().enumerate() {
        let relative: FVector = std::array::from_fn(|axis| vertex[axis] - axis_origin[axis]);
        let value = relative[0] * axis_normal[0]
            + relative[1] * axis_normal[1]
            + relative[2] * axis_normal[2];
        if value < minimum {
            minimum = value;
            minimum_index = index;
        }
        if value > maximum {
            maximum = value;
            maximum_index = index;
        }
    }
    (minimum, maximum, minimum_index, maximum_index)
}

/// Project a capsule segment onto an axis and return min, max and endpoint indices.
pub fn project_capsule_onto_axis(
    capsule: &FCapsule,
    axis_normal: FVector,
    axis_origin: FVector,
) -> (f64, f64, usize, usize) {
    let (start, end) = capsule.segment();
    let start_relative: FVector = std::array::from_fn(|axis| start[axis] - axis_origin[axis]);
    let end_relative: FVector = std::array::from_fn(|axis| end[axis] - axis_origin[axis]);
    let start_value = start_relative[0] * axis_normal[0]
        + start_relative[1] * axis_normal[1]
        + start_relative[2] * axis_normal[2];
    let end_value = end_relative[0] * axis_normal[0]
        + end_relative[1] * axis_normal[1]
        + end_relative[2] * axis_normal[2];
    if start_value <= end_value {
        (start_value, end_value, 0, 1)
    } else {
        (end_value, start_value, 1, 0)
    }
}

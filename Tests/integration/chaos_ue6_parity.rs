use std::path::Path;

/// Parse three floating point values from one oracle line.
fn parse_vector(parts: &[&str]) -> Result<[f64; 3], String> {
    let values: Vec<f64> = parts
        .iter()
        .map(|value| value.parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|error| format!("Failed to parse oracle vector: {error}"))?;
    if values.len() != 3 {
        return Err("Oracle vector requires three values".into());
    }
    Ok([values[0], values[1], values[2]])
}

/// Compare a UE 6 box ray trace snapshot with the local box raycast result.
pub fn run() -> Result<(), String> {
    let Some(root) = std::env::var_os("UE_SIM_ORACLE_DIR") else {
        return Ok(());
    };
    let path = Path::new(&root).join("chaos").join("ray_box.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut ray: Option<([f64; 3], [f64; 3], f64)> = None;
    let mut hit: Option<([f64; 3], [f64; 3], f64)> = None;
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 8 && parts[0] == "ray" {
            let start = parse_vector(&parts[1..4])?;
            let direction = parse_vector(&parts[4..7])?;
            let length = parts[7]
                .parse::<f64>()
                .map_err(|error| format!("Failed to parse oracle ray length: {error}"))?;
            ray = Some((start, direction, length));
        } else if parts.len() == 8 && parts[0] == "hit" {
            let location = parse_vector(&parts[1..4])?;
            let normal = parse_vector(&parts[4..7])?;
            let distance = parts[7]
                .parse::<f64>()
                .map_err(|error| format!("Failed to parse oracle hit distance: {error}"))?;
            hit = Some((location, normal, distance));
        }
    }
    let Some((start, direction, length)) = ray else {
        return Err("Oracle ray_box.txt has no ray line".into());
    };
    let Some((expected_location, expected_normal, expected_distance)) = hit else {
        return Err("Oracle ray_box.txt has no hit line".into());
    };
    let direction_length = direction[0].hypot(direction[1]).hypot(direction[2]);
    if direction_length <= 1e-12 {
        return Err("Oracle ray direction is degenerate".into());
    }
    let unit_direction = direction.map(|value| value / direction_length);
    let box_shape = chaos::FImplicitBox3::axis_aligned([0., 0., 0.], [50., 50., 50.])
        .map_err(|error| format!("Build parity box: {error}"))?;
    let raycast = box_shape
        .raycast(start, unit_direction, length)
        .ok_or("Local box raycast missed the UE 6 oracle hit")?;
    let location: [f64; 3] =
        std::array::from_fn(|axis| start[axis] + unit_direction[axis] * raycast.entry);
    for axis in 0..3 {
        if (raycast.entry - expected_distance).abs() > 1e-4 {
            return Err(format!(
                "Ray entry mismatch: {} vs {}",
                raycast.entry, expected_distance
            ));
        }
        if (location[axis] - expected_location[axis]).abs() > 1e-4 {
            return Err(format!(
                "Ray location axis {axis} mismatch: {} vs {}",
                location[axis], expected_location[axis]
            ));
        }
    }
    let (_, normal) = box_shape.phi_with_normal(location);
    for axis in 0..3 {
        if (normal[axis] - expected_normal[axis]).abs() > 1e-4 {
            return Err(format!(
                "Ray normal axis {axis} mismatch: {} vs {}",
                normal[axis], expected_normal[axis]
            ));
        }
    }
    Ok(())
}

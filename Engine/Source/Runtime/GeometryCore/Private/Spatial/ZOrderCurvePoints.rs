use crate::math_util::FAxisAlignedBox3d;

/// Morton / Z-order space-filling curve sorting for 2D and 3D point clouds matching UE 6 FZOrderCurvePoints.
#[derive(Debug, Default, Clone)]
pub struct FZOrderCurvePoints {
    pub order: Vec<i32>,
}

impl FZOrderCurvePoints {
    /// Sort 2D points along a 2D Morton Z-order curve into `self.order`.
    pub fn compute_2d(&mut self, points: &[[f64; 2]]) {
        self.order.clear();
        if points.is_empty() {
            return;
        }
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for &p in points {
            min[0] = min[0].min(p[0]);
            min[1] = min[1].min(p[1]);
            max[0] = max[0].max(p[0]);
            max[1] = max[1].max(p[1]);
        }
        let extent = (max[0] - min[0]).max(max[1] - min[1]).max(1.0e-12);
        let scale = 65535.0 / extent;
        let mut keyed: Vec<(u32, i32)> = points
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let qx = ((p[0] - min[0]) * scale).clamp(0.0, 65535.0) as u32;
                let qy = ((p[1] - min[1]) * scale).clamp(0.0, 65535.0) as u32;
                (morton_2d(qx, qy), i as i32)
            })
            .collect();
        keyed.sort_by_key(|&(code, idx)| (code, idx));
        self.order = keyed.into_iter().map(|(_, idx)| idx).collect();
    }

    /// Sort 3D points along a 3D Morton Z-order curve into `self.order`.
    pub fn compute_3d(&mut self, points: &[[f64; 3]]) {
        self.order.clear();
        if points.is_empty() {
            return;
        }
        let mut bounds = FAxisAlignedBox3d::empty();
        for &p in points {
            bounds.contain(p);
        }
        let extent = (bounds.max[0] - bounds.min[0])
            .max(bounds.max[1] - bounds.min[1])
            .max(bounds.max[2] - bounds.min[2])
            .max(1.0e-12);
        let scale = 1023.0 / extent;
        let mut keyed: Vec<(u32, i32)> = points
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let qx = ((p[0] - bounds.min[0]) * scale).clamp(0.0, 1023.0) as u32;
                let qy = ((p[1] - bounds.min[1]) * scale).clamp(0.0, 1023.0) as u32;
                let qz = ((p[2] - bounds.min[2]) * scale).clamp(0.0, 1023.0) as u32;
                (morton_3d(qx, qy, qz), i as i32)
            })
            .collect();
        keyed.sort_by_key(|&(code, idx)| (code, idx));
        self.order = keyed.into_iter().map(|(_, idx)| idx).collect();
    }
}

/// Spread lower 16 bits across even bit positions for 2D Morton interleaving.
fn part1_by1(mut x: u32) -> u32 {
    x &= 0x0000_FFFF;
    x = (x ^ (x << 8)) & 0x00FF_00FF;
    x = (x ^ (x << 4)) & 0x0F0F_0F0F;
    x = (x ^ (x << 2)) & 0x3333_3333;
    (x ^ (x << 1)) & 0x5555_5555
}

/// Interleave two 16-bit quantized coordinates into a 32-bit Morton code.
pub fn morton_2d(x: u32, y: u32) -> u32 {
    part1_by1(x) | (part1_by1(y) << 1)
}

/// Spread lower 10 bits across every third bit position for 3D Morton interleaving.
fn part1_by2(mut x: u32) -> u32 {
    x &= 0x0000_03FF;
    x = (x ^ (x << 16)) & 0xFF00_00FF;
    x = (x ^ (x << 8)) & 0x0300_F00F;
    x = (x ^ (x << 4)) & 0x030C_30C3;
    (x ^ (x << 2)) & 0x0924_9249
}

/// Interleave three 10-bit quantized coordinates into a 30-bit Morton code.
pub fn morton_3d(x: u32, y: u32, z: u32) -> u32 {
    part1_by2(x) | (part1_by2(y) << 1) | (part1_by2(z) << 2)
}

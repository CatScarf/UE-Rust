/// Jacobian rows emitted by the ALU simplex noise derivative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraMatrix3x4 {
    pub rows: [[f32; 4]; 3],
}

impl FNiagaraMatrix3x4 {
    /// Return one Jacobian row.
    pub fn row(&self, index: usize) -> [f32; 4] {
        self.rows.get(index).copied().unwrap_or([0.0; 4])
    }

    /// Return one Jacobian element.
    pub fn element(&self, row: usize, column: usize) -> f32 {
        self.row(row).get(column).copied().unwrap_or(0.0)
    }
}

/// Advance three 16-bit PCG streams from an integer lattice point.
fn rand3d_pcg16(point: [i32; 3]) -> [i32; 3] {
    const MUL: u32 = 1_664_525;
    const ADD: u32 = 1_013_904_223;
    let mut x = (point[0] as u32).wrapping_mul(MUL).wrapping_add(ADD);
    let mut y = (point[1] as u32).wrapping_mul(MUL).wrapping_add(ADD);
    let mut z = (point[2] as u32).wrapping_mul(MUL).wrapping_add(ADD);
    x = x.wrapping_add(y.wrapping_mul(z));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    x = x.wrapping_add(y.wrapping_mul(z));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    [(x >> 16) as i32, (y >> 16) as i32, (z >> 16) as i32]
}

/// Floor a three-component position into integer lattice coordinates.
fn vector_floor_to_int(value: [f32; 3]) -> [i32; 3] {
    [
        value[0].floor() as i32,
        value[1].floor() as i32,
        value[2].floor() as i32,
    ]
}

/// Turn a random seed into a three-dimensional simplex noise offset.
pub fn simplex_noise_offset_from_seed(seed: u32) -> [f32; 3] {
    let random = rand3d_pcg16([seed as i32, seed as i32, seed as i32]);
    [
        random[0] as f32 / 100.0,
        random[1] as f32 / 100.0,
        random[2] as f32 / 100.0,
    ]
}

/// Decode one 16-bit random gradient into a three-dimensional vector.
fn simplex_gvec(random: i32) -> [f32; 3] {
    let scale = [1.0 / 16384.0, 1.0 / 8192.0, 1.0 / 4096.0];
    [
        (random & 0x8000) as f32 * scale[0] - 1.0,
        (random & 0x4000) as f32 * scale[1] - 1.0,
        (random & 0x2000) as f32 * scale[2] - 1.0,
    ]
}

/// Compute the 3x4 simplex noise Jacobian used for curl noise.
pub fn jacobian_simplex_alu(value: [f32; 3]) -> FNiagaraMatrix3x4 {
    let skew = (value[0] + value[1] + value[2]) * (1.0 / 3.0);
    let tet = [
        (value[0] + skew).floor(),
        (value[1] + skew).floor(),
        (value[2] + skew).floor(),
    ];
    let base_sum = (tet[0] + tet[1] + tet[2]) * (1.0 / 6.0);
    let base = [tet[0] - base_sum, tet[1] - base_sum, tet[2] - base_sum];
    let f = [value[0] - base[0], value[1] - base[1], value[2] - base[2]];
    let g: [f32; 3] = [
        if f[0] >= f[1] { 1.0 } else { 0.0 },
        if f[1] >= f[2] { 1.0 } else { 0.0 },
        if f[2] >= f[0] { 1.0 } else { 0.0 },
    ];
    let h: [f32; 3] = [1.0 - g[2], 1.0 - g[0], 1.0 - g[1]];
    let a1 = [
        g[0].min(h[0]) - 1.0 / 6.0,
        g[1].min(h[1]) - 1.0 / 6.0,
        g[2].min(h[2]) - 1.0 / 6.0,
    ];
    let a2 = [
        g[0].max(h[0]) - 1.0 / 3.0,
        g[1].max(h[1]) - 1.0 / 3.0,
        g[2].max(h[2]) - 1.0 / 3.0,
    ];
    let corners = [
        base,
        [base[0] + a1[0], base[1] + a1[1], base[2] + a1[2]],
        [base[0] + a2[0], base[1] + a2[1], base[2] + a2[2]],
        [base[0] + 0.5, base[1] + 0.5, base[2] + 0.5],
    ];
    let mut jacobian = FNiagaraMatrix3x4::default();
    for corner in corners {
        let rel = [
            value[0] - corner[0],
            value[1] - corner[1],
            value[2] - corner[2],
        ];
        let lattice = vector_floor_to_int([
            corner[0] * 6.0 + 0.5,
            corner[1] * 6.0 + 0.5,
            corner[2] * 6.0 + 0.5,
        ]);
        let random = rand3d_pcg16(lattice);
        let gvec_x = simplex_gvec(random[0]);
        let gvec_y = simplex_gvec(random[1]);
        let gvec_z = simplex_gvec(random[2]);
        let grad_x = gvec_x[0] * rel[0] + gvec_x[1] * rel[1] + gvec_x[2] * rel[2];
        let grad_y = gvec_y[0] * rel[0] + gvec_y[1] * rel[1] + gvec_y[2] * rel[2];
        let grad_z = gvec_z[0] * rel[0] + gvec_z[1] * rel[1] + gvec_z[2] * rel[2];
        const SCALE: f32 = 1024.0 / 375.0;
        let squared_distance = rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2];
        let s = (squared_distance + squared_distance).clamp(0.0, 1.0);
        let simplex_value = SCALE * (1.0 + s * (-3.0 + s * (3.0 - s)));
        let derivative_scale = SCALE * (-12.0 + s * (24.0 - s * 12.0));
        let contributions = [
            [
                simplex_value * gvec_x[0] + derivative_scale * grad_x * rel[0],
                simplex_value * gvec_x[1] + derivative_scale * grad_x * rel[1],
                simplex_value * gvec_x[2] + derivative_scale * grad_x * rel[2],
                simplex_value * grad_x,
            ],
            [
                simplex_value * gvec_y[0] + derivative_scale * grad_y * rel[0],
                simplex_value * gvec_y[1] + derivative_scale * grad_y * rel[1],
                simplex_value * gvec_y[2] + derivative_scale * grad_y * rel[2],
                simplex_value * grad_y,
            ],
            [
                simplex_value * gvec_z[0] + derivative_scale * grad_z * rel[0],
                simplex_value * gvec_z[1] + derivative_scale * grad_z * rel[1],
                simplex_value * gvec_z[2] + derivative_scale * grad_z * rel[2],
                simplex_value * grad_z,
            ],
        ];
        for (row, contribution) in jacobian.rows.iter_mut().zip(contributions) {
            for (slot, value) in row.iter_mut().zip(contribution) {
                *slot += value;
            }
        }
    }
    jacobian
}

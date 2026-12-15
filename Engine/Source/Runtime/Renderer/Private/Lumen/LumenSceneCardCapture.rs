use crate::lumen_mesh_cards::FLumenCard;
use std::array::from_fn;

pub struct FCardPageRenderData {
    pub card_index: usize,
    pub page_index: u32,
    pub resample_last_lighting: bool,
    pub copy_card_index: Option<u32>,
    pub axis_x_flipped: bool,
    pub retain_in_place: bool,
    pub card_uv_rect: [f32; 4],
    pub capture_rect: [[u32; 2]; 2],
    pub physical_rect: [[u32; 2]; 2],
    pub view_origin: [f64; 3],
    pub view_rotation: [[f32; 3]; 3],
    pub projection: [[f64; 4]; 4],
}

impl FCardPageRenderData {
    /// Cache the off-axis reversed-Z projection of the page's dilated UV rectangle.
    fn cache_projection_matrix(extent: [f32; 3], uv: [f32; 4]) -> [[f64; 4]; 4] {
        let [x, y, z, w] = uv.map(|v| 2. * v - 1.);
        let l = f64::from(x * 0.5 * extent[0]);
        let r = f64::from(z * 0.5 * extent[0]);
        let b = f64::from(-w * 0.5 * extent[1]);
        let t = f64::from(-y * 0.5 * extent[1]);
        let z_scale = f64::from(1. / (2. * extent[2]));
        [
            [1. / (r - l), 0., 0., 0.],
            [0., 1. / (t - b), 0., 0.],
            [0., 0., -z_scale, 0.],
            [(l + r) / (l - r), (t + b) / (b - t), 1., 1.],
        ]
    }

    /// Position the camera at the front of the world box and point it toward negative Z.
    pub(super) fn new(
        card: &FLumenCard,
        card_index: usize,
        page_index: u32,
        card_uv_rect: [f32; 4],
        capture_rect: [[u32; 2]; 2],
        physical_rect: [[u32; 2]; 2],
        resample_last_lighting: bool,
    ) -> Self {
        let [x, y, z] = card.world_axes;
        let view_origin =
            from_fn(|i| card.world_origin[i] + f64::from(card.world_extent[2] * z[i]));
        let view_rotation = from_fn(|i| [x[i], y[i], -z[i]]);
        let projection = Self::cache_projection_matrix(card.world_extent, card_uv_rect);
        Self {
            card_index,
            page_index,
            resample_last_lighting,
            retain_in_place: false,
            copy_card_index: None,
            axis_x_flipped: false,
            card_uv_rect,
            capture_rect,
            physical_rect,
            view_origin,
            view_rotation,
            projection,
        }
    }

    /// Project world geometry into the page view before API-specific raster adjustment.
    pub fn project(&self, point: [f64; 3]) -> [f64; 3] {
        let offset: [f64; 3] = from_fn(|i| point[i] - self.view_origin[i]);
        from_fn(|axis| {
            let coordinate = (0..3)
                .map(|i| offset[i] * f64::from(self.view_rotation[i][axis]))
                .sum::<f64>();
            coordinate * self.projection[axis][axis] + self.projection[3][axis]
        })
    }
}

impl FCardPageRenderData {
    /// Translate the indexed stream's origin before composing the card projection.
    pub fn translated_world_to_clip(&self, origin: [f32; 3]) -> [[f32; 4]; 4] {
        let mut matrix = [[0.; 4]; 4];
        for (i, row) in matrix[..3].iter_mut().enumerate() {
            for (axis, element) in row[..3].iter_mut().enumerate() {
                *element =
                    (f64::from(self.view_rotation[i][axis]) * self.projection[axis][axis]) as f32;
            }
        }
        let [x, y, z] = self.project(origin.map(f64::from)).map(|v| v as f32);
        matrix[3] = [x, y, z, 1.];
        matrix
    }

    /// Invert the page viewport and projection at pixel centers in the capture atlas.
    pub fn sv_position_to_translated_world(&self) -> [[f32; 4]; 4] {
        let [[left, top], [right, bottom]] = self.capture_rect;
        let dx = 2. / f64::from(right - left);
        let dy = -2. / f64::from(bottom - top);
        let scale = [dx, dy, 1.];
        let bias = [-1. - f64::from(left) * dx, 1. - f64::from(top) * dy, 0.];
        let mut inverse = [[0.; 4]; 4];
        for (i, rotation) in self.view_rotation.iter().enumerate() {
            let mut translation = 0.;
            for (axis, &coefficient) in rotation.iter().enumerate() {
                let basis = f64::from(coefficient) / self.projection[axis][axis];
                inverse[axis][i] = (basis * scale[axis]) as f32;
                translation += basis * (bias[axis] - self.projection[3][axis]);
            }
            inverse[3][i] = translation as f32;
        }
        inverse[3][3] = 1.;
        inverse
    }

    /// Fill the shader's camera constants, rotation and cached-lighting exposure.
    fn material_view(&self, clock: [f32; 2], cached_ev: f32) -> [[f32; 4]; 12] {
        let mut view = [[0.; 4]; 12];
        let [x, y, z] = self.view_origin.map(|v| v as f32);
        view[0] = [x, y, z, clock[0]];
        let [fx, fy, fz] = self.view_rotation.map(|axis| axis[2]);
        view[1] = [fx, fy, fz, clock[1]];
        view[2..6].copy_from_slice(&self.sv_position_to_translated_world());
        for (out, axis) in view[7..10].iter_mut().zip(self.view_rotation) {
            out[..3].copy_from_slice(&axis);
        }
        view[10][3] = 1.;
        view[11][0] = cached_ev.clamp(-16., 16.).exp2().recip();
        view
    }

    /// Retain the full primitive section ranges instead of camera-visible spans.
    pub(super) fn draw(
        &self,
        pass: &rhi::FRHIBasePass,
        sections: &[rhi::FRHICardDraw],
    ) -> rhi::FRHICardPage {
        rhi::FRHICardPage {
            card_index: self.card_index,
            page_index: self.page_index,
            resample_last_lighting: self.resample_last_lighting,
            copy_card_index: self.copy_card_index,
            axis_x_flipped: self.axis_x_flipped,
            card_uv_rect: self.card_uv_rect,
            retain_in_place: self.retain_in_place,
            rect: self.capture_rect,
            destination: self.physical_rect,
            transform: self.translated_world_to_clip(pass.geometry_origin),
            view: self.material_view(pass.clock, 4.),
            sections: sections.to_vec(),
        }
    }
}

use crate::lumen_mesh_cards::FLumenCard;
use std::array::from_fn;

pub struct FCardPageRenderData {
    pub card_index: usize,
    pub page_index: u32,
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
    ) -> Self {
        let [x, y, z] = card.world_axes;
        let view_origin =
            from_fn(|i| card.world_origin[i] + f64::from(card.world_extent[2] * z[i]));
        let view_rotation = from_fn(|i| [x[i], y[i], -z[i]]);
        let projection = Self::cache_projection_matrix(card.world_extent, card_uv_rect);
        Self {
            card_index,
            page_index,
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

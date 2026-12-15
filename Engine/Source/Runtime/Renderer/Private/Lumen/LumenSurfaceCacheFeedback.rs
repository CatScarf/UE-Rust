use crate::lumen_mesh_cards::{FLumenCard, MAX_RES_LEVEL, MIN_RES_LEVEL};
use crate::lumen_scene_rendering::FSurfaceCacheRequest;
use rhi::FRHISurfaceCacheFeedback;

const MIN_PAGE_HITS: u32 = 16;

#[derive(Default)]
pub struct FLumenSurfaceCacheFeedback {
    pub(crate) readback: FRHISurfaceCacheFeedback,
    frame_index: u32,
    buffer_size: u32,

    compacted: Vec<[u32; 2]>,
}

impl FLumenSurfaceCacheFeedback {
    /// Track time in feedback submissions independently of the capture budget.
    pub fn frame_index(&self) -> u32 {
        self.frame_index
    }

    /// Reverse the tile sequence bits before separating the interleaved X and Y lanes.
    pub fn tile_jitter(&self) -> [u32; 2] {
        let bits = FRHISurfaceCacheFeedback::TILE_SIZE.ilog2();
        let address = self.frame_index.reverse_bits() >> (32 - 2 * bits);
        std::array::from_fn(|axis| {
            (0..bits).fold(0, |value, bit| {
                value | (((address >> (2 * bit + axis as u32)) & 1) << bit)
            })
        })
    }

    /// Consume the most recent fenced allocation without retaining a pointer into mapped memory.
    pub(super) fn gather(&mut self) -> Result<(), String> {
        self.compacted.clear();
        let Some(data) = self
            .readback
            .take()
            .map_err(|e| format!("Receive Lumen feedback: {e}"))?
        else {
            return Ok(());
        };
        self.buffer_size = data.capacity;
        self.compacted = data.samples;
        self.frame_index = self.frame_index.wrapping_add(1);
        Ok(())
    }

    /// Measure the nearest point on the oriented card in double precision before binning.
    fn distance(card: &FLumenCard, origins: &[[f64; 3]]) -> f32 {
        let mut nearest = f32::MAX;
        for origin in origins {
            let delta: [f64; 3] = std::array::from_fn(|i| origin[i] - card.world_origin[i]);
            let mut square = 0.;
            for (axis, half) in card.world_axes.iter().zip(card.world_extent) {
                let local = delta[0] * f64::from(axis[0])
                    + delta[1] * f64::from(axis[1])
                    + delta[2] * f64::from(axis[2]);
                let gap = (local.abs() - f64::from(half)).max(0.);
                square += gap * gap;
            }
            nearest = nearest.min(square as f32);
        }
        nearest.sqrt()
    }

    /// Reject stale card indices and project packed page coordinates into the current aspect ratio.
    pub(super) fn requests<'a>(
        &'a self,
        cards: &'a [&'a FLumenCard],
        origins: &'a [[f64; 3]],
    ) -> impl Iterator<Item = FSurfaceCacheRequest> + 'a {
        self.compacted.iter().filter_map(move |&[address, info]| {
            let hits = info >> 16;
            if hits <= MIN_PAGE_HITS {
                return None;
            }
            let card_index = (address & 0x00ff_ffff) as usize;
            let card = cards.get(card_index)?;
            let res_level = (address >> 24).clamp(MIN_RES_LEVEL, MAX_RES_LEVEL);
            let [width, height] = card.mip_map_desc(res_level)?.size_in_pages;
            let x = (info & 255).min(width - 1);
            let y = ((info >> 8) & 255).min(height - 1);
            let normalized = hits as f32 / self.buffer_size as f32;
            let distance = Self::distance(card, origins) + (2500. + 2500. * (1. - normalized));
            Some(FSurfaceCacheRequest {
                card_index,
                res_level,
                local_page: Some((x + y * width) as usize),
                distance_bin: FSurfaceCacheRequest::distance_bin(distance),
            })
        })
    }
}

use crate::lumen_mesh_cards::{FLumenCard, MAX_RES_LEVEL, MIN_RES_LEVEL};
use crate::lumen_scene_rendering::FSurfaceCacheRequest;
use rhi::FRHISurfaceCacheFeedback;

#[derive(Default)]
pub struct FLumenSurfaceCacheFeedback {
    pub(crate) readback: FRHISurfaceCacheFeedback,
    frame_index: u32,
    buffer_size: u32,

    compacted: Vec<[u32; 2]>,
    high_res_last_used: Vec<u32>,
}

impl FLumenSurfaceCacheFeedback {
    /// Track time in feedback submissions independently of the capture budget.
    pub fn frame_index(&self) -> u32 {
        self.frame_index
    }

    /// Select a deterministic feedback texel from the current submission index.
    pub fn tile_jitter(&self, tile_size: u32) -> [u32; 2] {
        let bits = tile_size.clamp(1, 256).next_power_of_two().ilog2();
        let address = self
            .frame_index
            .reverse_bits()
            .checked_shr(32 - 2 * bits)
            .unwrap_or(0);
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
        self.merge_page_usage(&data.high_res_last_used);
        self.frame_index = self.frame_index.wrapping_add(1);
        Ok(())
    }

    /// Merge nonzero stamps from the completed scatter while preserving untouched page ages.
    fn merge_page_usage(&mut self, submitted: &[u32]) {
        self.high_res_last_used.resize(submitted.len(), 0);
        for (previous, &stamp) in self.high_res_last_used.iter_mut().zip(submitted) {
            if stamp != 0 {
                *previous = stamp;
            }
        }
    }

    /// Retire usage as soon as a virtual address changes its owning card or mapping.
    pub(super) fn invalidate_usage(&mut self, dirty: &[usize]) {
        for &page in dirty {
            if let Some(stamp) = self.high_res_last_used.get_mut(page) {
                *stamp = 0;
            }
        }
    }

    /// Test the lighting scheduler's inclusive two-frame window on the surface update clock.
    pub(super) fn recently_used(&self, page: usize, frame: u32) -> bool {
        self.high_res_last_used
            .get(page)
            .is_some_and(|&stamp| stamp <= frame && stamp.wrapping_add(2) >= frame)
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
        minimum_hits: f32,
    ) -> impl Iterator<Item = FSurfaceCacheRequest> + 'a {
        self.compacted.iter().filter_map(move |&[address, info]| {
            let hits = info >> 16;
            if hits as f32 <= minimum_hits {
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

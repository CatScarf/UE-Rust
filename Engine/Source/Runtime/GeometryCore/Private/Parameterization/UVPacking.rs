use crate::dynamic_mesh_overlay::FDynamicMeshUVOverlay;
use crate::parameterization_box_packing::pack_boxes_in_domain;
use crate::parameterization_uv_space_allocator::{
    EUVSpaceAllocatorMode, FUVRect, FUVSpaceAllocator,
};
use std::collections::BTreeSet;

/// UV chart packing configuration matching UE 6 FUVPacker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FUVPacker {
    pub texture_resolution: u32,
    pub gutter_size: f32,
    pub allow_flips: bool,
    pub preserve_rotation: bool,
    pub preserve_scale: bool,
    pub apply_gutter_to_atlas_border: bool,
}

impl Default for FUVPacker {
    /// Construct UV packer with UE 6 defaults (`512`, gutter `1.0`).
    fn default() -> Self {
        Self {
            texture_resolution: 512,
            gutter_size: 1.0,
            allow_flips: false,
            preserve_rotation: false,
            preserve_scale: false,
            apply_gutter_to_atlas_border: false,
        }
    }
}

/// UV island bounding box and triangle list used during packing.
#[derive(Debug, Default, Clone)]
pub struct FUVIsland {
    pub id: i32,
    pub triangles: Vec<i32>,
    pub min_uv: [f64; 2],
    pub max_uv: [f64; 2],
}

impl FUVPacker {
    /// Pack disconnected UV islands in `uv_overlay` into the unit square `[0, 1]^2` using shelf box packing.
    pub fn stack_pack(
        &self,
        uv_overlay: &mut FDynamicMeshUVOverlay,
        islands: &[FUVIsland],
    ) -> bool {
        if islands.is_empty() {
            return true;
        }
        let res = f64::from(self.texture_resolution.max(1));
        let gap = f64::from(self.gutter_size.max(0.0)) / res;
        let sizes: Vec<[f64; 2]> = islands
            .iter()
            .map(|isl| {
                [
                    (isl.max_uv[0] - isl.min_uv[0]).max(1.0 / res),
                    (isl.max_uv[1] - isl.min_uv[1]).max(1.0 / res),
                ]
            })
            .collect();
        let packed = pack_boxes_in_domain(&sizes, gap, 1.0, 1.0, 20);
        let scale = if self.preserve_scale {
            1.0
        } else {
            packed.scale
        };

        for (isl, &corner) in islands.iter().zip(packed.min_corners.iter()) {
            let mut elems = BTreeSet::new();
            for &tid in &isl.triangles {
                let tri = uv_overlay.get_triangle(tid);
                for eid in [tri.a, tri.b, tri.c] {
                    if uv_overlay.is_element(eid) {
                        elems.insert(eid);
                    }
                }
            }
            for eid in elems {
                if let Some(uv) = uv_overlay.get_element(eid) {
                    let u = (f64::from(uv[0]) - isl.min_uv[0]) * scale + corner[0];
                    let v = (f64::from(uv[1]) - isl.min_uv[1]) * scale + corner[1];
                    uv_overlay.set_element(eid, [u as f32, v as f32]);
                }
            }
        }
        true
    }

    /// Standard texel-rasterized chart packer matching UE 6 FUVPacker::StandardPack.
    pub fn standard_pack(
        &self,
        uv_overlay: &mut FDynamicMeshUVOverlay,
        islands: &[FUVIsland],
    ) -> bool {
        if islands.is_empty() {
            return true;
        }
        let res = self.texture_resolution.max(16);
        let gutter = self.gutter_size.max(0.0).ceil() as u32;
        let mut allocator = FUVSpaceAllocator::new(EUVSpaceAllocatorMode::UsedSegments, res, res);

        let mut order: Vec<usize> = (0..islands.len()).collect();
        order.sort_by(|&a, &b| {
            let area_a = (islands[a].max_uv[0] - islands[a].min_uv[0])
                * (islands[a].max_uv[1] - islands[a].min_uv[1]);
            let area_b = (islands[b].max_uv[0] - islands[b].min_uv[0])
                * (islands[b].max_uv[1] - islands[b].min_uv[1]);
            area_b.total_cmp(&area_a).then(a.cmp(&b))
        });

        let total_area: f64 = islands
            .iter()
            .map(|i| (i.max_uv[0] - i.min_uv[0]).max(0.0) * (i.max_uv[1] - i.min_uv[1]).max(0.0))
            .sum();
        let mut scale = if self.preserve_scale || total_area <= 0.0 {
            1.0
        } else {
            (0.85 / total_area).sqrt()
        };

        for _ in 0..8 {
            allocator.clear();
            let mut placements = vec![FUVRect::default(); islands.len()];
            let mut all_fit = true;
            for &idx in &order {
                let isl = &islands[idx];
                let w = (((isl.max_uv[0] - isl.min_uv[0]) * scale * f64::from(res)).ceil() as u32)
                    .max(1)
                    + gutter;
                let h = (((isl.max_uv[1] - isl.min_uv[1]) * scale * f64::from(res)).ceil() as u32)
                    .max(1)
                    + gutter;
                let mut rect = FUVRect { x: 0, y: 0, w, h };
                if allocator.find(&mut rect) {
                    allocator.alloc(rect);
                    placements[idx] = rect;
                } else {
                    all_fit = false;
                    break;
                }
            }
            if all_fit {
                let inv_res = 1.0 / f64::from(res);
                for (isl, rect) in islands.iter().zip(placements.iter()) {
                    let mut elems = BTreeSet::new();
                    for &tid in &isl.triangles {
                        let tri = uv_overlay.get_triangle(tid);
                        for eid in [tri.a, tri.b, tri.c] {
                            if uv_overlay.is_element(eid) {
                                elems.insert(eid);
                            }
                        }
                    }
                    let ox = f64::from(rect.x) * inv_res;
                    let oy = f64::from(rect.y) * inv_res;
                    for eid in elems {
                        if let Some(uv) = uv_overlay.get_element(eid) {
                            let u = (f64::from(uv[0]) - isl.min_uv[0]) * scale + ox;
                            let v = (f64::from(uv[1]) - isl.min_uv[1]) * scale + oy;
                            uv_overlay.set_element(eid, [u as f32, v as f32]);
                        }
                    }
                }
                return true;
            }
            scale *= 0.8;
        }
        self.stack_pack(uv_overlay, islands)
    }
}

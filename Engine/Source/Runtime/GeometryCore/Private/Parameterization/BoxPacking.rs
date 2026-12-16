/// Axis-aligned 2D rectangle matching UE 6 FAxisAlignedBox2d for box packing.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FBox2d {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl FBox2d {
    /// Construct a 2D box from `(min, max)`.
    pub fn new(min: [f64; 2], max: [f64; 2]) -> Self {
        Self { min, max }
    }

    /// Return horizontal width `max[0] - min[0]`.
    pub fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    /// Return vertical height `max[1] - min[1]`.
    pub fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }

    /// Return true when a box of `size` fits at the min corner of this rectangle.
    pub fn fits_in(&self, size: [f64; 2]) -> bool {
        self.min[0] + size[0] <= self.max[0] && self.min[1] + size[1] <= self.max[1]
    }
}

/// Output of shelf-based 2D box packing matching UE 6 BoxPacking.cpp.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FBoxPackingResult {
    pub min_corners: Vec<[f64; 2]>,
    pub scale: f64,
    pub total_height: f64,
}

/// Pack 2D boxes of `sizes` onto shelves of width `target_width` with inter-box padding `gap`.
pub fn pack_boxes_on_shelves(
    sizes: &[[f64; 2]],
    scale: f64,
    gap: f64,
    target_width: f64,
) -> FBoxPackingResult {
    let n = sizes.len();
    let sanitized: Vec<[f64; 2]> = sizes
        .iter()
        .map(|&s| {
            [
                if s[0].is_finite() { s[0].max(0.0) } else { 0.0 },
                if s[1].is_finite() { s[1].max(0.0) } else { 0.0 },
            ]
        })
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| sanitized[b][1].total_cmp(&sanitized[a][1]).then(a.cmp(&b)));

    let mut min_widths_from = vec![f64::MAX; n + 1];
    for i in (0..n).rev() {
        min_widths_from[i] = min_widths_from[i + 1].min(sanitized[order[i]][0]);
    }
    let min_height = order
        .last()
        .map_or(0.0, |&last| sanitized[last][1] * scale + gap);

    let padding = 0.5 * gap;
    let mut free_rects: Vec<FBox2d> = Vec::new();
    let mut min_corners = vec![[0.0; 2]; n];
    let mut shelves_height = 0.0;

    for (order_idx, &box_idx) in order.iter().enumerate() {
        let padded = [
            sanitized[box_idx][0] * scale + gap,
            sanitized[box_idx][1] * scale + gap,
        ];
        let mut best_rect: Option<usize> = None;
        let mut best_area = f64::MAX;
        let mut best_height = f64::MAX;
        for (ri, rect) in free_rects.iter().enumerate() {
            let h = rect.height();
            let area = rect.width() * h;
            if rect.fits_in(padded) && (area < best_area || (area == best_area && h < best_height))
            {
                best_rect = Some(ri);
                best_area = area;
                best_height = h;
            }
        }
        let rect = if let Some(ri) = best_rect {
            free_rects.swap_remove(ri)
        } else {
            let w = target_width.max(padded[0]);
            let r = FBox2d::new([0.0, shelves_height], [w, shelves_height + padded[1]]);
            shelves_height += padded[1];
            r
        };
        min_corners[box_idx] = [rect.min[0] + padding, rect.min[1] + padding];

        let box_max = [rect.min[0] + padded[0], rect.min[1] + padded[1]];
        let above_spans = (rect.max[0] - box_max[0]) <= (rect.max[1] - box_max[1]);
        free_rects.push(FBox2d::new(
            [box_max[0], rect.min[1]],
            [
                rect.max[0],
                if above_spans { box_max[1] } else { rect.max[1] },
            ],
        ));
        free_rects.push(FBox2d::new(
            [rect.min[0], box_max[1]],
            [
                if above_spans { rect.max[0] } else { box_max[0] },
                rect.max[1],
            ],
        ));

        let next_min_w = min_widths_from[order_idx + 1] * scale + gap;
        free_rects.retain(|r| r.width() >= next_min_w && r.height() >= min_height);
    }

    FBoxPackingResult {
        min_corners,
        scale,
        total_height: shelves_height,
    }
}

/// Find the largest uniform scale fitting `sizes` inside `[0, target_width] x [0, target_height]` via binary search.
pub fn pack_boxes_in_domain(
    sizes: &[[f64; 2]],
    gap: f64,
    target_width: f64,
    target_height: f64,
    iterations: usize,
) -> FBoxPackingResult {
    if sizes.is_empty() || target_width <= 0.0 || target_height <= 0.0 {
        return FBoxPackingResult::default();
    }
    let total_area: f64 = sizes.iter().map(|s| s[0].max(0.0) * s[1].max(0.0)).sum();
    let max_w = sizes.iter().map(|s| s[0]).fold(0.0f64, f64::max);
    let max_h = sizes.iter().map(|s| s[1]).fold(0.0f64, f64::max);
    let mut hi = ((target_width * target_height) / total_area.max(1.0e-12)).sqrt();
    if max_w > 0.0 {
        hi = hi.min((target_width - gap).max(0.0) / max_w);
    }
    if max_h > 0.0 {
        hi = hi.min((target_height - gap).max(0.0) / max_h);
    }
    let mut lo = 0.0;
    let mut best = pack_boxes_on_shelves(sizes, 0.0, gap, target_width);
    for _ in 0..iterations.max(12) {
        let mid = 0.5 * (lo + hi);
        let trial = pack_boxes_on_shelves(sizes, mid, gap, target_width);
        if trial.total_height <= target_height {
            best = trial;
            lo = mid;
        } else {
            hi = mid;
        }
    }
    best
}

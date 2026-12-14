#[path = "SAnimNotifyPanel.rs"]
mod notify;
pub use notify::SAnimNotifyPanel;
use slate_core::{Point, Rect, style::FStyleColors as Style};
use ue_core::transform::FTransform;
use ue_engine::reference_skeleton::FReferenceSkeleton;

#[derive(Default)]
pub struct FAnimationViewportClient {
    yaw: i32,
    pitch: i32,
    zoom: i32,
}

impl FAnimationViewportClient {
    /// Orbit the orthographic preview in fixed angular steps.
    pub fn orbit(&mut self, yaw: i32, pitch: i32) {
        self.yaw = (self.yaw + yaw.rem_euclid(360)).rem_euclid(360);
        self.pitch = self.pitch.saturating_add(pitch).clamp(-90, 90);
    }

    /// Zoom around the selected bone while preserving an exact fit at zero.
    pub fn zoom(&mut self, steps: i32) {
        self.zoom = self.zoom.saturating_add(steps).clamp(0, 16)
    }

    /// Fit an imported bounding sphere and reserve reversed depth for all mesh orientations.
    pub fn mesh_projection(
        &self,
        rect: Rect,
        center: [f64; 3],
        radius: f64,
        target: [f64; 3],
    ) -> [[f32; 4]; 4] {
        let (sy, cy) = f64::from(self.yaw).to_radians().sin_cos();
        let (sp, cp) = f64::from(self.pitch).to_radians().sin_cos();
        let w = f64::from(rect.width().max(1));
        let h = f64::from(rect.height().max(1));
        let scale = w.min(h) * 2_f64.powf(f64::from(self.zoom) / 4.) / radius;
        let right = [-sy, cy, 0.];
        let up = [-cy * sp, -sy * sp, cp];
        let forward = [cy * cp, sy * cp, sp];
        let focus = if self.zoom > 0 { target } else { center };
        let mut matrix = [[0.; 4]; 4];
        for i in 0..3 {
            matrix[i] = [
                (right[i] * scale / w) as f32,
                (up[i] * scale / h) as f32,
                (forward[i] / (2. * radius)) as f32,
                0.,
            ];
            matrix[3][0] -= matrix[i][0] * focus[i] as f32;
            matrix[3][1] -= matrix[i][1] * focus[i] as f32;
            matrix[3][2] -= matrix[i][2] * center[i] as f32;
        }
        matrix[3][2] += 0.5;
        matrix[3][3] = 1.;
        matrix
    }

    /// Resolve projected coordinates in the view plane and retain depth for picking.
    fn project(&self, pose: &[FTransform], rect: Rect, selected: usize) -> Vec<(Point, f64)> {
        let (sy, cy) = f64::from(self.yaw).to_radians().sin_cos();
        let (sp, cp) = f64::from(self.pitch).to_radians().sin_cos();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut projected = Vec::with_capacity(pose.len());
        for bone in pose {
            let [x, y, z] = bone.translation;
            let forward = x * cy + y * sy;
            let p = [
                y * cy - x * sy,
                forward * sp - z * cp,
                forward * cp + z * sp,
            ];
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
            projected.push(p)
        }
        let width = f64::from(rect.width());
        let height = f64::from(rect.height());
        let fit = (width / (hi[0] - lo[0]).max(1.0e-6)).min(height / (hi[1] - lo[1]).max(1.0e-6));
        let scale = fit * 2_f64.powf(f64::from(self.zoom) / 4.);
        let center = if self.zoom > 0 {
            projected[selected]
        } else {
            [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, 0.]
        };
        projected
            .into_iter()
            .map(|[x, y, depth]| {
                (
                    Point {
                        x: (f64::from(rect.min.x) + width * 0.5 + (x - center[0]) * scale).round()
                            as i32,
                        y: (f64::from(rect.min.y) + height * 0.5 + (y - center[1]) * scale).round()
                            as i32,
                    },
                    depth,
                )
            })
            .collect()
    }

    /// Draw parent links and register the nearest visible joint with the Slate hit grid.
    pub fn draw_bones<A: Copy>(
        &self,
        ui: &mut slate::SCanvas<A>,
        view: Rect,
        skeleton: &FReferenceSkeleton,
        pose: &[FTransform],
        selected: usize,
        pick: impl Fn(usize) -> A,
    ) {
        if pose.len() != skeleton.bones().len()
            || selected >= pose.len()
            || view.width() < 16
            || view.height() < 16
        {
            return;
        }
        let saved = ui.draw.clip;
        let mut clip = view;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        ui.draw.fill(view, slate::RECESSED);
        let bounds = slate_core::layout::FMargin::symmetric(8, 8).inset(view);
        let points = self.project(pose, bounds, selected);
        let mut order: Vec<_> = (0..pose.len()).collect();
        order.sort_by(|&a, &b| points[a].1.total_cmp(&points[b].1));
        let mut parents = vec![false; pose.len()];
        let mut current = skeleton.bones()[selected].parent_index;
        while let Some(i) = current {
            parents[i] = true;
            current = skeleton.bones()[i].parent_index
        }
        let color = |i: usize| {
            if i == selected {
                slate::ACCENT
            } else if parents[i] {
                Style::FOREGROUND
            } else if i >= skeleton.raw_count() {
                Style::PRIMARY
            } else {
                slate::MUTED
            }
        };
        let mut nearest = None;
        let mut distance = i64::MAX;
        for &i in &order {
            let p = points[i].0;
            if let Some(parent) = skeleton.bones()[i].parent_index {
                let base = points[parent].0;
                ui.draw.line(base.x, base.y, p.x, p.y, color(i));
            }
            if view.contains(p) {
                let dx = i64::from(p.x - ui.pointer.x);
                let dy = i64::from(p.y - ui.pointer.y);
                let d = dx * dx + dy * dy;
                if d <= distance && d <= 36 {
                    nearest = Some(i);
                    distance = d
                }
            }
        }
        for i in order {
            let p = points[i].0;
            if !view.contains(p) {
                continue;
            }
            let hover = nearest == Some(i);
            let radius = if i == selected || hover { 4 } else { 2 };
            let joint = Rect::new(p.x - radius, p.y - radius, p.x + radius, p.y + radius);
            ui.draw.rounded(
                joint,
                if hover { Style::FOREGROUND } else { color(i) },
                radius as u16,
            );
            ui.hit(joint, pick(i));
        }
        if let Some(i) = nearest {
            let p = points[i].0;
            ui.hit(Rect::new(p.x - 6, p.y - 6, p.x + 7, p.y + 7), pick(i));
            ui.label(
                slate_core::layout::FMargin::symmetric(6, 0).inset(Rect::new(
                    view.min.x,
                    view.min.y,
                    view.max.x,
                    view.min.y + 22,
                )),
                &skeleton.bones()[i].name,
                slate_core::font::FSlateFontInfo::NORMAL,
                slate::FG,
            );
        }
        ui.draw.set_clip(saved);
    }
}

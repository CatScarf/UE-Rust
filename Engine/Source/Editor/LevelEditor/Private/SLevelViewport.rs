use super::{Action, Canvas};
use slate_core::{Point, Rect};
use ue_engine::{FSceneView, UWorld};

pub struct Camera {
    pub frame: Option<([f32; 3], [f32; 3])>,
    pub yaw: f32,
    pub tilt: f32,
    pub zoom: f32,
    pub grid: bool,
    pub lit: bool,
}

impl Default for Camera {
    /// Look down at the floor from a raised diagonal position.
    fn default() -> Self {
        Self {
            frame: None,
            yaw: 0.63,
            tilt: 0.44,
            zoom: 1.,
            grid: true,
            lit: true,
        }
    }
}

impl Camera {
    /// Build the current view and decoration flags.
    pub fn view(&self, rect: Rect, selected: Option<usize>) -> FSceneView {
        let mut view = FSceneView::orbit(rect, self.yaw, self.tilt, self.zoom);
        if let Some((center, size)) = self.frame {
            view.frame(center, size);
        }
        view.grid = self.grid;
        view.lit = self.lit;
        view.selected = selected;
        view
    }

    /// Reserve the GPU viewport and draw the transform handles in Slate.
    pub fn paint(&self, ui: &mut Canvas, rect: Rect, world: &UWorld, selected: Option<usize>) {
        ui.draw.set_clip(rect);
        ui.draw.viewport(rect);
        ui.hit(rect, Action::Orbit);
        let view = self.view(rect, selected);
        if world.partition.is_none()
            && let Some(index) = selected
            && let Some(actor) = world.actors.get(index)
            && actor.visible
            && let Some(p) = view.project(actor.location)
            && rect.contains(p)
        {
            for (i, color) in [0xf14c41, 0x83ce40, 0x278ef1].into_iter().enumerate() {
                let mut tip = actor.location;
                let distance = (0..3)
                    .map(|j| (actor.location[j] - view.origin[j]) * view.forward[j])
                    .sum::<f32>();
                tip[i] += distance * 0.095 / self.zoom;
                if let Some(q) = view.project(tip)
                    && rect.contains(q)
                {
                    let dx = (q.x - p.x) as f32;
                    let dy = (q.y - p.y) as f32;
                    let norm = dx.hypot(dy).max(1.);
                    let end = |side: f32| Point {
                        x: q.x - ((13. * dx + side * dy) / norm) as i32,
                        y: q.y - ((13. * dy - side * dx) / norm) as i32,
                    };
                    for d in -1..=1 {
                        ui.draw.line(p.x + d, p.y, q.x + d, q.y, color);
                    }
                    ui.draw.triangle([q, end(5.), end(-5.)], color);
                    ui.hit(
                        Rect::new(q.x - 9, q.y - 9, q.x + 10, q.y + 10),
                        Action::Axis(i),
                    );
                }
            }
        }
        ui.draw.set_clip(ui.draw.bounds);
    }
}

use super::{Action, Canvas};
use slate_core::{Point, Rect};
use ue_engine::{FSceneView, UWorld};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ELevelViewportType {
    Perspective,
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}

impl ELevelViewportType {
    pub const VIEWS: [Self; 7] = [
        Self::Perspective,
        Self::Top,
        Self::Bottom,
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
    ];

    /// Name the current camera in the viewport switcher.
    pub fn caption(self) -> &'static str {
        match self {
            Self::Perspective => "Perspective",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Front => "Front",
            Self::Back => "Back",
        }
    }

    /// Return screen right, screen up and view direction for an orthographic viewport.
    fn basis(self) -> Option<[[f32; 3]; 3]> {
        let x = [1., 0., 0.];
        let y = [0., 1., 0.];
        let z = [0., 0., 1.];
        let neg = |v: [f32; 3]| v.map(|f| -f);
        Some(match self {
            Self::Perspective => return None,
            Self::Top => [y, x, neg(z)],
            Self::Bottom => [neg(y), x, z],
            Self::Front => [neg(y), z, neg(x)],
            Self::Back => [y, z, x],
            Self::Left => [x, z, neg(y)],
            Self::Right => [neg(x), z, y],
        })
    }
}

pub struct Camera {
    pub pose: Option<ue_engine::FLevelViewportInfo>,
    pub projection: ELevelViewportType,
    pub pan: [f32; 2],
    pub frame: Option<([f32; 3], [f32; 3])>,
    pub yaw: f32,
    pub tilt: f32,
    pub zoom: f32,
    pub grid: bool,
    pub mode: ue_engine::EViewModeIndex,
    pub mesh_edges: bool,
}

impl Default for Camera {
    /// Look down at the floor from a raised diagonal position.
    fn default() -> Self {
        Self {
            pose: None,
            pan: [0.; 2],
            projection: ELevelViewportType::Perspective,
            frame: None,
            yaw: 0.63,
            tilt: 0.44,
            zoom: 1.,
            grid: true,
            mode: Default::default(),
            mesh_edges: false,
        }
    }
}

impl Camera {
    /// Build the current view and decoration flags.
    pub fn view(&self, rect: Rect, selected: Option<usize>) -> FSceneView {
        let mut view = FSceneView::orbit(rect, self.yaw, self.tilt, self.zoom);
        if let Some(basis) = self.projection.basis() {
            let (center, size) = self.frame.unwrap_or(([0.; 3], [1000.; 3]));
            view.orthographic(basis, center, size, self.zoom);
            view.center[0] += self.pan[0];
            view.center[1] += self.pan[1];
        } else if let Some(pose) = self.pose {
            view.perspective(pose, self.zoom);
        } else if let Some((center, size)) = self.frame {
            view.frame(center, size);
        }
        view.grid = self.grid;
        view.mode = self.mode;
        view.mesh_edges = self.mesh_edges;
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
                tip[i] += if view.parallel {
                    80. / view.focal
                } else {
                    distance * 0.095 / self.zoom
                };
                if let Some(q) = view.project(tip)
                    && rect.contains(q)
                {
                    let dx = (q.x - p.x) as f32;
                    let dy = (q.y - p.y) as f32;
                    let norm = dx.hypot(dy);
                    if norm < 14. {
                        continue;
                    }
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
        let (x, y) = (rect.min.x + 53, rect.max.y - 48);
        for (i, (name, color)) in [("X", 0xf34d46), ("Y", 0x8dd940), ("Z", 0x4095ff)]
            .into_iter()
            .enumerate()
        {
            let (u, v) = (view.right[i], -view.up[i]);
            if u.hypot(v) < 0.1 {
                continue;
            }
            let (a, b) = (x + (u * 31.) as i32, y + (v * 31.) as i32);
            ui.draw.line(x, y, a, b, color);
            ui.draw.line(x + 1, y + 1, a + 1, b + 1, color);
            ui.draw.text(
                x + (u * 40.) as i32 - 4,
                y + (v * 40.) as i32 + 4,
                name,
                13,
                color,
            );
        }
        ui.draw.set_clip(ui.draw.bounds);
    }
}

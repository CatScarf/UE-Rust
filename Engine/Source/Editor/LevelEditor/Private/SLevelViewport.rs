use super::{Action, Canvas};
use slate_core::{Point, Rect};
use ue_engine::{AActor, UWorld};

pub struct Camera {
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
            yaw: 0.63,
            tilt: 0.44,
            zoom: 1.,
            grid: true,
            lit: true,
        }
    }
}

impl Camera {
    /// Transform a world coordinate into camera space.
    fn view(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.yaw.sin_cos();
        let (st, ct) = self.tilt.sin_cos();
        let depth = x * s + y * c;
        [x * c - y * s, depth * st + z * ct, depth * ct - z * st]
    }

    /// Project a point with a focal length relative to the viewport width.
    fn project(&self, rect: Rect, p: [f32; 3]) -> Point {
        let [x, y, z] = self.view(p);
        let scale = rect.width() as f32 * 0.82 * self.zoom / (1200. + z).max(250.);
        Point {
            x: rect.min.x + rect.width() / 2 + (x * scale) as i32,
            y: rect.min.y + rect.height() / 2 + 55 - (y * scale) as i32,
        }
    }

    /// Paint the background and depth-sort visible scene objects.
    pub fn paint(&self, ui: &mut Canvas, rect: Rect, world: &UWorld, selected: Option<usize>) {
        ui.draw.set_clip(rect);
        ui.hit(rect, Action::Orbit);
        for y in rect.min.y..rect.max.y {
            let t = ((y - rect.min.y) as f32 / rect.height() as f32 * 2.5).min(1.);
            let channel = |a: f32, b: f32| (a + (b - a) * t) as u32;
            let sky = channel(75., 197.) << 16 | channel(129., 213.) << 8 | channel(177., 226.);
            ui.draw
                .fill(Rect::new(rect.min.x, y, rect.max.x, y + 1), sky);
        }
        let mut indices: Vec<_> = world
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.visible)
            .collect();
        indices.sort_by(|(_, a), (_, b)| {
            (b.size[0] > 500.)
                .cmp(&(a.size[0] > 500.))
                .then_with(|| self.view(b.location)[2].total_cmp(&self.view(a.location)[2]))
        });
        for (i, a) in indices {
            self.actor(
                ui,
                rect,
                a,
                i,
                selected == Some(i),
                world.actors.iter().any(|v| v.visible && v.size[0] > 500.),
            );
        }
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Draw a convex box from the farthest visible face to the nearest.
    fn actor(
        &self,
        ui: &mut Canvas,
        r: Rect,
        a: &AActor,
        index: usize,
        selected: bool,
        ground: bool,
    ) {
        let world: [[f32; 3]; 8] = std::array::from_fn(|i| {
            std::array::from_fn(|axis| {
                a.location[axis] + a.size[axis] * if i & (1 << axis) == 0 { -0.5 } else { 0.5 }
            })
        });
        let pts = world.map(|p| self.project(r, p));
        let faces = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        let mut order = [0, 1, 2, 3, 4, 5];
        let depth = |face: usize| {
            faces[face]
                .iter()
                .map(|&i| self.view(world[i])[2])
                .sum::<f32>()
        };
        order.sort_by(|&i, &j| depth(j).total_cmp(&depth(i)));
        let floor = a.size[0] > 500.;
        if ground && !floor && self.lit {
            self.shadow(ui, r, a);
        }
        for face in order {
            let [p, q, s, t] = faces[face].map(|i| pts[i]);
            let mut color = if self.lit {
                [0x51565d, 0xdde1e6, 0x929ba4, 0x76828e, 0xb7c0c9, 0x72808c][face]
            } else {
                0xb9bdc0
            };
            if floor {
                color = if face == 1 { 0x898f95 } else { 0x5c6369 };
            }
            ui.draw.triangle([p, q, s], color);
            ui.draw.triangle([p, s, t], color);
            if floor && face == 1 && self.grid {
                self.floor_grid(ui, r, a);
            }
        }
        let xs = pts.map(|p| p.x);
        let ys = pts.map(|p| p.y);
        let bounds = Rect::new(
            xs.into_iter().min().unwrap_or_default(),
            ys.into_iter().min().unwrap_or_default(),
            xs.into_iter().max().unwrap_or_default(),
            ys.into_iter().max().unwrap_or_default(),
        );
        if !floor {
            ui.hit(bounds, Action::Select(index));
        }
        if selected {
            self.outline(ui, &pts);
            self.gizmo(ui, r, a);
        }
    }

    /// Project directional shadows onto the construction plane.
    fn shadow(&self, ui: &mut Canvas, r: Rect, a: &AActor) {
        let [x, y, z] = a.location;
        let [w, d, h] = a.size.map(|n| n * 0.5);
        let dx = (z + h) * 0.82;
        let dy = (z + h) * 0.44;
        let hull = [
            [x - w, y - d],
            [x + w, y - d],
            [x + w + dx, y - d + dy],
            [x + w + dx, y + d + dy],
            [x - w + dx, y + d + dy],
            [x - w, y + d],
        ]
        .map(|[u, v]| self.project(r, [u, v, 0.]));
        for i in 1..5 {
            ui.draw.triangle([hull[0], hull[i], hull[i + 1]], 0x505966);
        }
    }

    /// Trace the convex screen silhouette of a selected box.
    fn outline(&self, ui: &mut Canvas, points: &[Point; 8]) {
        for (i, &a) in points.iter().enumerate() {
            for axis in [1, 2, 4] {
                if i & axis != 0 {
                    continue;
                }
                let b = points[i | axis];
                let side = |p: &Point| {
                    i64::from(p.x - a.x) * i64::from(b.y - a.y)
                        - i64::from(p.y - a.y) * i64::from(b.x - a.x)
                };
                if points.iter().all(|p| side(p) >= 0) || points.iter().all(|p| side(p) <= 0) {
                    ui.draw.line(a.x, a.y, b.x, b.y, 0xff9c16);
                    ui.draw.line(a.x, a.y + 1, b.x, b.y + 1, 0xff9c16);
                }
            }
        }
    }

    /// Project a regular construction grid onto the top face.
    fn floor_grid(&self, ui: &mut Canvas, r: Rect, a: &AActor) {
        for axis in 0..2 {
            for n in -10..=10 {
                let end = |sign: f32| {
                    let mut p = a.location;
                    p[axis] += sign * a.size[axis] * 0.5;
                    p[1 - axis] += a.size[1 - axis] * n as f32 / 20.;
                    p[2] += a.size[2] * 0.5;
                    self.project(r, p)
                };
                let (l, h) = (end(-1.), end(1.));
                ui.draw.line(
                    l.x,
                    l.y,
                    h.x,
                    h.y,
                    if n % 5 == 0 { 0x656b70 } else { 0x787e84 },
                );
            }
        }
    }

    /// Display the selected actor's local axes at its pivot.
    fn gizmo(&self, ui: &mut Canvas, r: Rect, a: &AActor) {
        let p = self.project(r, a.location);
        for (i, color) in [0xf14c41, 0x83ce40, 0x278ef1].into_iter().enumerate() {
            let mut tip = a.location;
            tip[i] += 112.;
            let q = self.project(r, tip);
            for d in -1..=1 {
                ui.draw.line(p.x + d, p.y, q.x + d, q.y, color);
            }
            ui.draw
                .fill(Rect::new(q.x - 3, q.y - 3, q.x + 4, q.y + 4), color);
        }
    }
}

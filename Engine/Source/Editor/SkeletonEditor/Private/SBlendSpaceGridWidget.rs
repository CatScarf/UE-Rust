use slate::SCanvas;
use slate_core::{Point, Rect, font::FSlateFontInfo as Font};
use ue_engine::blend_space::FBlendSpaceInstance;

pub(super) struct SBlendSpaceGridWidget;

impl SBlendSpaceGridWidget {
    /// Convert an editor position to the authored axes, with the origin at bottom left.
    pub fn input(blend: &FBlendSpaceInstance, rect: Rect, point: Point) -> [f64; 2] {
        let x = f64::from(point.x - rect.min.x) / f64::from((rect.width() - 1).max(1));
        let y = f64::from(rect.max.y - 1 - point.y) / f64::from((rect.height() - 1).max(1));
        let mut input = [blend.space.axes[0].value(x), blend.space.axes[1].value(y)];
        if let Some(line) = &blend.space.line {
            input[1 - line.axis] = blend.space.samples[0].input[1 - line.axis]
        }
        input
    }

    /// Draw the authored triangulation and mark the live input on the same axes.
    pub fn paint<A: Copy>(ui: &mut SCanvas<A>, rect: Rect, blend: &FBlendSpaceInstance, action: A) {
        if rect.width() < 2 || rect.height() < 2 {
            return;
        }
        let space = &blend.space;
        let cursor = blend.normalized_input();
        let [x, y] = &space.axes;
        let header = Rect::new(
            rect.min.x,
            rect.min.y,
            rect.max.x,
            (rect.min.y + 22).min(rect.max.y),
        );
        let caption = if let Some(line) = &space.line {
            let axis = &space.axes[line.axis];
            format!("{} {:.2}", axis.name, axis.value(cursor[line.axis]))
        } else {
            format!(
                "{} {:.1}    {} {:.1}",
                x.name,
                x.value(cursor[0]),
                y.name,
                y.value(cursor[1])
            )
        };
        ui.label(header, &caption, Font::NORMAL, slate::FG);
        let plot = Rect::new(rect.min.x, header.max.y, rect.max.x, rect.max.y);
        if plot.height() < 2 {
            return;
        }
        let saved = ui.draw.clip;
        let mut clip = plot;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        ui.draw.fill(plot, slate::RECESSED);
        let project = |[u, v]: [f64; 2]| Point {
            x: plot.min.x + (u.clamp(0., 1.) * f64::from(plot.width() - 1)).round() as i32,
            y: plot.max.y - 1 - (v.clamp(0., 1.) * f64::from(plot.height() - 1)).round() as i32,
        };
        let grid = slate::PANEL;
        if let Some(line) = &space.line {
            let mut a = cursor;
            let mut b = cursor;
            a[line.axis] = 0.;
            b[line.axis] = 1.;
            let start = project(a);
            let end = project(b);
            ui.draw.line(start.x, start.y, end.x, end.y, slate::FG);
        }
        for t in &space.triangles {
            let points = t.vertices.map(project);
            for i in 0..3 {
                let a = points[i];
                let b = points[(i + 1) % 3];
                ui.draw.line(a.x, a.y, b.x, b.y, grid);
            }
        }
        for sample in &space.samples {
            let p = project([x.normalize(sample.input[0]), y.normalize(sample.input[1])]);
            ui.draw
                .rounded(Rect::new(p.x - 2, p.y - 2, p.x + 3, p.y + 3), slate::FG, 2);
        }
        let p = project(cursor);
        ui.draw
            .line(p.x, plot.min.y, p.x, plot.max.y - 1, slate::ACCENT);
        ui.draw
            .line(plot.min.x, p.y, plot.max.x - 1, p.y, slate::ACCENT);
        ui.draw.rounded(
            Rect::new(p.x - 4, p.y - 4, p.x + 5, p.y + 5),
            slate::ACCENT,
            4,
        );
        ui.draw.set_clip(saved);
        ui.hit(plot, action);
    }
}

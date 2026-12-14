use level_editor::{Canvas, SLevelEditor};
use slate_core::{Point, Rect};
use ue_engine::FSceneView;

pub(super) struct FDragToolActorFrustumSelect {
    start: Point,
    viewport: Rect,
    append: bool,
}

impl FDragToolActorFrustumSelect {
    /// Capture the initial perspective view bounds and additive selection modifier.
    pub(super) fn begin(view: &FSceneView, start: Point, append: bool) -> Option<Self> {
        (!view.parallel && view.rect.contains(start)).then_some(Self {
            start,
            viewport: view.rect,
            append,
        })
    }

    /// Normalize both drag directions and keep the final sample inside the viewport.
    fn bounds(&self, end: Point) -> Rect {
        let x = end.x.clamp(self.viewport.min.x, self.viewport.max.x - 1);
        let y = end.y.clamp(self.viewport.min.y, self.viewport.max.y - 1);
        Rect::new(
            self.start.x.min(x),
            self.start.y.min(y),
            self.start.x.max(x) + 1,
            self.start.y.max(y) + 1,
        )
    }

    /// Draw the editor selection outline without disturbing the hit-test list.
    pub(super) fn paint(&self, canvas: &mut Canvas, end: Point) {
        let r = self.bounds(end);
        let (x, y) = (r.min.x, r.min.y);
        let (u, v) = (r.max.x - 1, r.max.y - 1);
        for (a, b, c, d) in [(x, y, u, y), (u, y, u, v), (u, v, x, v), (x, v, x, y)] {
            canvas.draw.line(a, b, c, d, 0xffffff);
        }
    }

    /// Resolve the complete batch before changing editor selection.
    pub(super) fn finish(
        self,
        scene: &mut renderer::FSceneRenderer,
        editor: &mut SLevelEditor,
        view: &FSceneView,
        end: Point,
    ) -> Result<(), String> {
        let r = self.bounds(end);
        let actors = scene
            .actors_in_hit_proxy(view, &editor.world, [r.min.x, r.min.y, r.max.x, r.max.y])
            .map_err(|e| format!("Resolve drag rectangle: {e}"))?;
        editor.select_frustum(&actors, self.append);
        Ok(())
    }
}

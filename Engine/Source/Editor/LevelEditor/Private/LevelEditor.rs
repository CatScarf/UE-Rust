use super::{Action, Canvas, SLevelEditor};
use slate::{ACCENT, EOrientation, FTabManager, SDockTab, SSplitter};
use slate_core::FText;
use slate_core::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Content,
    Outliner,
    Details,
}

impl SDockTab for Panel {
    /// Bind tab identifiers to their editor captions.
    fn label(self) -> (slate::Icon, &'static str) {
        match self {
            Self::Content => (
                slate::Icon::ContentBrowser,
                FText::localized("ContentBrowser", "ContentBrowserTabName", "Content Browser"),
            ),
            Self::Outliner => (
                slate::Icon::Outliner,
                FText::localized("LevelEditor", "SceneOutlinerTabTitle", "Outliner"),
            ),
            Self::Details => (
                slate::Icon::Details,
                FText::localized("LevelEditor", "DetailsTabTitle", "Details"),
            ),
        }
    }
}

#[derive(Clone, Copy)]
enum Gesture {
    Tab(Panel, Point),
    Divider(usize, i32, [Option<f32>; 3]),
}

pub(super) struct LevelLayout {
    pub tabs: FTabManager<Panel, 3>,
    ratios: [Option<f32>; 3],
    project: bool,
    gesture: Option<Gesture>,
}

impl Default for LevelLayout {
    /// Start with a bottom browser and two separate inspector wells.
    fn default() -> Self {
        Self {
            tabs: FTabManager::new([Panel::Content, Panel::Outliner, Panel::Details]),
            ratios: [None; 3],
            project: false,
            gesture: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Geometry {
    pub viewport: Rect,
    pub wells: [Rect; 3],
    handles: [Option<SSplitter>; 3],
}

impl Geometry {
    /// Allocate child slots only for occupied wells.
    fn arrange(
        tabs: &FTabManager<Panel, 3>,
        ratios: [Option<f32>; 3],
        project: bool,
        w: i32,
        h: i32,
    ) -> Self {
        let mut g = Self::default();
        let mut main = if project {
            Rect::new(7, 105, (w - 7).max(7), (h - 39).max(105))
        } else {
            Rect::new(5, 98, (w - 4).max(5), (h - 34).max(98))
        };
        let extent = main.height();
        let preferred = |index: usize, span: i32, default: i32| {
            ratios[index].map_or(default, |ratio| (ratio * span as f32).round() as i32)
        };
        let upper = tabs.active(1).is_some();
        let lower = tabs.active(2).is_some();
        if upper || lower {
            let cut = preferred(0, main.width() - 4, w - (w / 4).clamp(330, 455) - 9);
            let side = SSplitter::arrange(main, EOrientation::Horizontal, cut, [480, 244]);
            main = side.first;
            g.handles[0] = Some(side);
            if upper && lower {
                let split = SSplitter::arrange(
                    side.second,
                    EOrientation::Vertical,
                    preferred(1, extent, extent * 2 / 5),
                    [164, 180],
                );
                g.wells[1] = split.first;
                g.wells[2] = split.second;
                g.handles[1] = Some(split);
            } else {
                g.wells[if upper { 1 } else { 2 }] = side.second;
            }
        }
        main.min.y = if project { 137.min(main.max.y) } else { 100 };
        if tabs.active(0).is_some() {
            let cut = preferred(2, main.height(), main.height() - (h / 4).clamp(150, 300));
            let split = SSplitter::arrange(main, EOrientation::Vertical, cut, [160, 150]);
            main = split.first;
            g.wells[0] = split.second;
            g.handles[2] = Some(split);
        }
        g.viewport = main;
        g
    }

    /// Accept a tab over a well or at a collapsed edge of the viewport.
    fn target(&self, p: Point) -> Option<usize> {
        for (i, r) in self.wells.iter().enumerate() {
            if r.contains(p) {
                if i == 1 && self.wells[2].height() == 0 && p.y >= r.max.y - 48 {
                    return Some(2);
                }
                if i == 2
                    && self.wells[1].height() == 0
                    && p.y >= r.min.y + slate::SDockingTabStack::<Panel>::MINOR_HEIGHT
                    && p.y < r.min.y + 78
                {
                    return Some(1);
                }
                return Some(i);
            }
        }
        let v = self.viewport;
        if v.contains(p) {
            if p.y >= v.max.y - 80 {
                return Some(0);
            }
            if p.x >= v.max.x - 88 {
                return Some(if p.y < v.min.y + v.height() / 2 { 1 } else { 2 });
            }
        }
        None
    }
}

impl LevelLayout {
    /// Start a project with the Content Browser closed and the inspector split above Details.
    pub(super) fn project() -> Self {
        let mut layout = Self {
            project: true,
            ratios: [Some(0.8), Some(2. / 7.), None],
            ..Default::default()
        };
        layout.tabs.show(Panel::Content, false);
        layout
    }

    /// Resolve physical bounds from the current splitter coefficients.
    pub fn geometry(&self, w: i32, h: i32) -> Geometry {
        Geometry::arrange(&self.tabs, self.ratios, self.project, w, h)
    }

    /// Calculate the actual result of the proposed drop without modifying the live layout.
    fn candidate(&self, w: i32, h: i32, p: Point) -> Option<(FTabManager<Panel, 3>, usize)> {
        let Gesture::Tab(tab, start) = self.gesture? else {
            return None;
        };
        if start.x.abs_diff(p.x) + start.y.abs_diff(p.y) < 5 {
            return None;
        }
        let g = self.geometry(w, h);
        let i = g.target(p)?;
        let mut proposed = self.tabs.clone();
        let r = g.wells[i];
        let index = if p.y < r.min.y + slate::SDockingTabStack::<Panel>::MINOR_HEIGHT {
            self.tabs.stacks[i].insertion(r, p.x, tab)
        } else {
            usize::MAX
        };
        proposed.dock(tab, i, index);
        Some((proposed, i))
    }

    /// Render the active tab strip, divider handles and pending drop outline.
    pub fn paint(&self, ui: &mut Canvas, g: &Geometry) {
        for (i, &r) in g.wells.iter().enumerate() {
            if self.tabs.active(i).is_some() {
                self.tabs.stacks[i].paint(ui, r, Action::Tab, Action::Close);
            }
        }
        for (i, s) in g.handles.iter().enumerate() {
            if let Some(s) = s {
                s.paint(
                    ui,
                    Action::Resize(i),
                    matches!(self.gesture,Some(Gesture::Divider(k,..)) if k==i),
                );
            }
        }
        if let Some(Gesture::Tab(tab, start)) = self.gesture {
            let p = ui.pointer;
            if start.x.abs_diff(p.x) + start.y.abs_diff(p.y) < 5 {
                return;
            }
            let b = ui.draw.bounds;
            let candidate = self.candidate(b.width(), b.height(), p);
            if let Some((tabs, index)) = &candidate {
                let r = Geometry::arrange(tabs, self.ratios, self.project, b.width(), b.height())
                    .wells[*index];
                let (x, y, u, v) = (r.min.x, r.min.y, r.max.x, r.max.y);
                for edge in [
                    Rect::new(x, y, u, y + 3),
                    Rect::new(x, v - 3, u, v),
                    Rect::new(x, y, x + 3, v),
                    Rect::new(u - 3, y, u, v),
                ] {
                    ui.draw.fill(edge, ACCENT);
                }
            }
            let width = slate::SDockingTabStack::<Panel>::MINOR_WIDTH;
            let height = slate::SDockingTabStack::<Panel>::MINOR_HEIGHT;
            let x = (p.x + 12).min(b.max.x - width);
            let y = (p.y + 12).min(b.max.y - height);
            ui.draw.fill(
                Rect::new(x, y, x + width, y + height),
                if candidate.is_some() {
                    ACCENT
                } else {
                    0x414141
                },
            );
            ui.label(
                Rect::new(x, y, x + width, y + height),
                tab.label().1,
                slate_core::font::FSlateFontInfo::NORMAL,
                0xffffff,
            );
        }
    }
}

impl SLevelEditor {
    /// Resolve a panel's currently visible body and tab area.
    pub fn panel(&self, w: i32, h: i32, tab: Panel) -> Option<Rect> {
        if self.preview {
            return None;
        }
        let g = self.layout.geometry(w, h);
        g.wells
            .into_iter()
            .enumerate()
            .find(|(i, _)| self.layout.tabs.active(*i) == Some(tab))
            .map(|(_, r)| r)
    }

    /// Capture a tab press or remember the grab offset and pre-drag coefficients.
    pub fn begin_dock(&mut self, b: Rect, p: Point, action: Action) {
        self.layout.gesture = match action {
            Action::Tab(t) if self.layout.tabs.visible(t) => {
                self.layout.tabs.show(t, true);
                Some(Gesture::Tab(t, p))
            }
            Action::Resize(i) => self
                .layout
                .geometry(b.width(), b.height())
                .handles
                .get(i)
                .and_then(|s| *s)
                .map(|s| Gesture::Divider(i, s.offset(p), self.layout.ratios)),
            _ => None,
        };
    }

    /// Resize relative to the parent so maximizing the window preserves the split.
    pub fn drag_dock(&mut self, b: Rect, p: Point) {
        if let Some(Gesture::Divider(i, offset, _)) = self.layout.gesture
            && let Some(s) = self.layout.geometry(b.width(), b.height()).handles[i]
        {
            let (delta, span) = if s.axis == EOrientation::Horizontal {
                (
                    p.x - offset - s.first.min.x,
                    s.second.max.x - s.first.min.x - 4,
                )
            } else {
                (p.y - offset - s.first.min.y, s.second.max.y - s.first.min.y)
            };
            self.layout.ratios[i] = Some(delta.clamp(0, span.max(1)) as f32 / span.max(1) as f32);
        }
    }

    /// Commit an accepted drop using the same geometry as its preview.
    pub fn end_dock(&mut self, b: Rect, p: Point) {
        self.drag_dock(b, p);
        if let Some((tabs, _)) = self.layout.candidate(b.width(), b.height(), p) {
            self.layout.tabs = tabs;
        }
        self.layout.gesture = None;
    }

    /// Discard an unfinished tab drag or restore the original divider positions.
    pub fn cancel_dock(&mut self) {
        if let Some(Gesture::Divider(_, _, ratios)) = self.layout.gesture.take() {
            self.layout.ratios = ratios;
        }
    }
}

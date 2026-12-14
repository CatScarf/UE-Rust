use super::EPersonaAction;
use slate::{SCanvas, SScrollBar};
use slate_core::{Rect, font::FSlateFontInfo as Font, style::FStyleColors as Style};
use ue_engine::reference_skeleton::FReferenceSkeleton;

pub(super) struct SSkeletonTree {
    collapsed: Vec<bool>,
    children: Vec<Vec<usize>>,
    rows: Vec<(usize, i32)>,
    reveal: Option<usize>,
}

impl SSkeletonTree {
    const ROW: i32 = 22;
    /// Create child lists independent of the serialized sibling order.
    pub fn new(skeleton: &FReferenceSkeleton) -> Self {
        let n = skeleton.bones().len();
        let mut children = vec![Vec::new(); n];
        for (i, bone) in skeleton.bones().iter().enumerate() {
            if let Some(p) = bone.parent_index {
                children[p].push(i)
            }
        }
        let mut tree = Self {
            collapsed: vec![false; n],
            children,
            rows: Vec::new(),
            reveal: None,
        };
        tree.refresh();
        tree
    }

    /// Traverse visible rows in stable depth-first order.
    fn refresh(&mut self) {
        self.rows.clear();
        if self.children.is_empty() {
            return;
        }
        let mut stack = vec![(0, 0)];
        while let Some((i, depth)) = stack.pop() {
            self.rows.push((i, depth));
            if !self.collapsed[i] {
                stack.extend(
                    self.children[i]
                        .iter()
                        .rev()
                        .map(|&child| (child, depth + 1)),
                );
            }
        }
    }

    /// Collapse or expand one branch, preserving descendants' disclosure states.
    pub fn toggle(&mut self, index: usize) {
        if let Some(closed) = self.collapsed.get_mut(index) {
            *closed = !*closed;
            self.reveal = None;
            self.refresh()
        }
    }

    /// Reveal a viewport selection through all collapsed ancestors.
    pub fn reveal(&mut self, skeleton: &FReferenceSkeleton, index: usize) {
        let mut parent = skeleton.bones()[index].parent_index;
        while let Some(i) = parent {
            self.collapsed[i] = false;
            parent = skeleton.bones()[i].parent_index;
        }
        self.refresh();
        self.reveal = Some(index);
    }

    /// Release automatic reveal when the user takes over scrolling.
    pub fn manual_scroll(&mut self) {
        self.reveal = None
    }

    /// Keep a selected row in view and share geometry with thumb dragging.
    pub fn scrollbar(&self, rect: Rect, offset: i32) -> SScrollBar {
        let mut requested = offset;
        if let Some(index) = self.reveal
            && let Some(pos) = self.rows.iter().position(|&(i, _)| i == index)
        {
            let y = pos as i32 * Self::ROW;
            requested = requested.min(y).max(y + Self::ROW - rect.height())
        }
        SScrollBar::vertical(rect, self.rows.len() as i32 * Self::ROW, requested)
    }

    /// Paint only visible hierarchy rows and route row and expander clicks separately.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        rect: Rect,
        skeleton: &FReferenceSkeleton,
        selected: usize,
        bar: SScrollBar,
        action: fn(EPersonaAction) -> A,
    ) {
        let saved = ui.draw.clip;
        let mut clip = rect;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        let right = if bar.range > 0 {
            bar.track.min.x
        } else {
            rect.max.x
        };
        for (row, &(index, level)) in self
            .rows
            .iter()
            .enumerate()
            .skip((bar.offset / Self::ROW) as usize)
        {
            let y = rect.min.y + row as i32 * Self::ROW - bar.offset;
            if y >= rect.max.y {
                break;
            }
            let bounds = Rect::new(rect.min.x, y, right, y + Self::ROW);
            if index == selected || bounds.contains(ui.pointer) {
                ui.draw.rounded(
                    bounds,
                    if index == selected {
                        Style::PRIMARY
                    } else {
                        Style::HOVER
                    },
                    3,
                );
            }
            ui.hit(bounds, action(EPersonaAction::Select(index)));
            let x = (rect.min.x + level * 12).min((right - 120).max(rect.min.x));
            if !self.children[index].is_empty() {
                let cell = Rect::new(x, y, x + Self::ROW, y + Self::ROW);
                ui.hit(cell, action(EPersonaAction::Branch(index)));
                let mid = y + Self::ROW / 2;
                let cx = x + Self::ROW / 2;
                let vertices = if self.collapsed[index] {
                    [(-2, -4), (2, 0), (-2, 4)]
                } else {
                    [(-4, -2), (4, -2), (0, 2)]
                };
                ui.draw.triangle(
                    vertices.map(|(dx, dy)| slate_core::Point {
                        x: cx + dx,
                        y: mid + dy,
                    }),
                    Style::FOREGROUND,
                );
            }
            if x + Self::ROW < right {
                let color = if index >= skeleton.raw_count() && index != selected {
                    slate::ACCENT
                } else {
                    slate::FG
                };
                ui.label(
                    Rect::new(x + Self::ROW, y, right, y + Self::ROW),
                    &skeleton.bones()[index].name,
                    Font::NORMAL,
                    color,
                );
            }
        }
        ui.draw.set_clip(saved);
    }
}

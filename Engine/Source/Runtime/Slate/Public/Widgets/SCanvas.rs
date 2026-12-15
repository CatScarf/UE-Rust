#[path = "../../Private/Widgets/Layout/SConstraintCanvas.rs"]
pub mod constraint_canvas;
#[path = "../../Private/Framework/MultiBox/SToolBarButtonBlock.rs"]
mod tools;
pub use tools::Icon;
#[path = "../../Private/Widgets/Views/SExpanderArrow.rs"]
mod expander;
pub use expander::SExpanderArrow;
#[path = "../../Private/Widgets/Input/SComboButton.rs"]
mod combo_button;
#[path = "../../Private/Widgets/Input/SMenuAnchor.rs"]
mod menu_anchor;
pub use combo_button::SComboButton;
#[path = "../../Private/Widgets/SToolTip.rs"]
mod tooltip;
pub use tooltip::SToolTip;
#[path = "../../Private/Framework/MultiBox/SMenuEntryBlock.rs"]
mod menu_entry;
pub use menu_anchor::{EMenuPlacement, SMenuAnchor};
pub use menu_entry::{FMenuBuilder, FMenuSearch};
#[path = "../../Private/Framework/MultiBox/SMultiBoxWidget.rs"]
mod multibox;
pub use menu_entry::{EUserInterfaceActionType, SMenuEntryBlock};
pub use multibox::{EToolBarBlock, FToolBarStyle, SMultiBoxWidget};
#[path = "../../Private/Widgets/Input/SSearchBox.rs"]
mod search;
pub use search::SSearchBox;
#[path = "../../Private/Widgets/Text/SInlineEditableTextBlock.rs"]
mod inline;
pub use inline::SInlineEditableTextBlock;
#[path = "../../Private/Widgets/Notifications/SPopUpErrorText.rs"]
mod popup_error;
pub use popup_error::SPopupErrorText;
#[path = "../../Private/Widgets/Input/SSpinBox.rs"]
mod spin_box;
pub use spin_box::SSpinBox;
#[path = "Input/SNumericEntryBox.rs"]
mod numeric_entry;
pub use numeric_entry::SNumericEntryBox;
#[path = "../../Private/Widgets/Layout/SBorder.rs"]
mod border;
#[path = "../../Private/Widgets/Views/SHeaderRow.rs"]
mod header;
#[path = "../../Private/Framework/Docking/LayoutService.rs"]
pub mod layout_service;
#[path = "../../Private/Framework/Docking/TabManager.rs"]
mod manager;
#[path = "../../Private/Widgets/Layout/SScrollBar.rs"]
mod scroll_bar;
#[path = "../../Private/Widgets/Layout/SBox.rs"]
mod sizing;
#[path = "../../Private/Widgets/Layout/SSplitter.rs"]
mod splitter;
pub use border::SBorder;
pub use header::SHeaderRow;
#[path = "../../Private/Widgets/Views/STreeView.rs"]
mod tree;
pub use scroll_bar::SScrollBar;
pub use tree::STreeView;
#[path = "../../Private/Widgets/Text/SlateTextBlockLayout.rs"]
mod text_layout;
pub use sizing::SBox;
pub use text_layout::FSlateTextBlockLayout;
#[path = "../../Private/Framework/Docking/SDockingTabStack.rs"]
mod stack;
pub use manager::FTabManager;
pub use splitter::{EOrientation, SSplitter, SSplitter2x2};
pub use stack::{SDockTab, SDockingTabStack};

use slate_core::{Color, FSlateWindowElementList, Point, Rect};

use slate_core::style::FStyleColors as Style;
pub const PANEL: Color = Style::PANEL;
pub const HEADER: Color = Style::HEADER;
pub const BACKGROUND: Color = Style::BACKGROUND;
pub const RECESSED: Color = Style::RECESSED;
pub const FG: Color = Style::FOREGROUND;
pub const ACCENT: Color = Style::PRIMARY;
pub const MUTED: Color = 0x969696;

pub struct SComplexGradient<'a> {
    pub colors: &'a [Color],
    pub orientation: EOrientation,
}

impl SComplexGradient<'_> {
    /// Arrange the gradient stops perpendicular to the direction of color change.
    pub fn paint(&self, draw: &mut FSlateWindowElementList, rect: Rect) {
        draw.gradient(
            rect,
            self.colors,
            self.orientation == EOrientation::Vertical,
        );
    }
}

struct FSpriteHitProxy {
    index: usize,
    element: usize,
    scene_clip: Option<Rect>,
    bounds: Rect,
    source: std::sync::Arc<slate_core::FObjectThumbnail>,
}

struct MenuRow<A> {
    hits: std::ops::Range<usize>,
    owner: Option<A>,
    child: Option<A>,
    panel_x: i32,
}

pub struct SCanvas<A> {
    menu_focus: Option<A>,
    menu_owner: Option<A>,
    menu_child: Option<A>,
    menu_rows: Vec<MenuRow<A>>,
    pub draw: FSlateWindowElementList,
    pub pointer: Point,
    pub transform: slate_core::FSlateLayoutTransform,
    hovered_icon: Option<SToolTip<A>>,
    icon_caption: Option<String>,
    hits: Vec<(Rect, A)>,
    sprites: Vec<FSpriteHitProxy>,
    edit_runs: Vec<(A, i32, slate_core::font::FSlateFontInfo)>,
}

impl<A: Copy> SCanvas<A> {
    /// Arrange a canvas and its hit grid for the current pointer.
    pub fn new(width: i32, height: i32, pointer: Point) -> Self {
        Self {
            draw: FSlateWindowElementList::new(width, height),
            pointer,
            transform: slate_core::FSlateLayoutTransform::IDENTITY,
            hovered_icon: None,
            icon_caption: None,
            hits: Vec::new(),
            menu_focus: None,
            menu_owner: None,
            menu_child: None,
            menu_rows: Vec::new(),
            sprites: Vec::new(),
            edit_runs: Vec::new(),
        }
    }

    /// Align a point-sized text run to its measured baseline inside the assigned slot.
    pub fn label(
        &mut self,
        bounds: Rect,
        label: &str,
        info: slate_core::font::FSlateFontInfo,
        color: Color,
    ) {
        let prev = self.draw.clip;
        let mut clip = bounds;
        clip.clip(prev);
        self.draw.set_clip(clip);
        let baseline = self
            .transform
            .measure(label, info)
            .map_or(bounds.max.y, |(_, height, ascent)| {
                bounds.min.y + (bounds.height() - height) / 2 + ascent
            });
        self.draw.styled_text(
            Point {
                x: bounds.min.x,
                y: baseline,
            },
            label,
            info,
            color,
        );
        self.draw.set_clip(prev);
    }

    /// Place a centered text block with the full precision of its allocated slot.
    pub fn centered_label(
        &mut self,
        bounds: Rect,
        text: &str,
        info: slate_core::font::FSlateFontInfo,
        color: Color,
    ) {
        let Some(y) = self.transform.centered_baseline(bounds, info) else {
            self.label(bounds, text, info, color);
            return;
        };
        self.label_at_baseline(bounds, text, info, color, y);
    }

    /// Paint a text layout whose first line starts at the content area's upper edge.
    pub fn first_line(
        &mut self,
        bounds: Rect,
        text: &str,
        info: slate_core::font::FSlateFontInfo,
        color: Color,
    ) {
        let Some(y) = self.transform.first_baseline(bounds.min.y, info) else {
            self.label(bounds, text, info, color);
            return;
        };
        self.label_at_baseline(bounds, text, info, color, y);
    }

    /// Preserve the baseline fraction until the containing draw list reaches the monitor.
    fn label_at_baseline(
        &mut self,
        bounds: Rect,
        text: &str,
        info: slate_core::font::FSlateFontInfo,
        color: Color,
        y: f32,
    ) {
        let prior = self.draw.clip;
        let mut clip = bounds;
        clip.clip(prior);
        self.draw.set_clip(clip);
        let start = self.draw.elements.len();
        let baseline = y.round() as i32;
        self.draw.styled_text(
            Point {
                x: bounds.min.x,
                y: baseline,
            },
            text,
            info,
            color,
        );
        self.draw
            .position_elements(start, [0., y - baseline as f32]);
        self.draw.set_clip(prior);
    }

    /// Find the most recently arranged clickable region for this command.
    pub fn anchor(&self, action: A) -> Option<Rect>
    where
        A: PartialEq,
    {
        self.hits
            .iter()
            .rev()
            .find(|(_, a)| *a == action)
            .map(|(r, _)| *r)
    }

    /// Capture the precise invoking slot when a command has multiple toolbar entries.
    pub fn anchor_at(&self, point: Point) -> Option<Rect> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(point))
            .map(|(r, _)| *r)
    }

    /// Pass keyboard focus into menu painting independently of the pointer.
    pub fn set_menu_focus(&mut self, focus: Option<A>) {
        self.menu_focus = focus;
    }

    /// Follow the arranged focus path within one popup, counting each split row once.
    pub fn next_menu_command(
        &self,
        owner: Option<A>,
        current: Option<A>,
        previous: bool,
    ) -> Option<A>
    where
        A: PartialEq,
    {
        let mut commands = self
            .menu_rows
            .iter()
            .filter(|row| row.owner == owner)
            .map(|row| self.hits[row.hits.end - 1].1);
        if previous {
            if let Some(active) = current {
                commands.rfind(|&command| command == active)?;
            }
            commands.next_back()
        } else {
            if let Some(active) = current {
                commands.find(|&command| command == active)?;
            }
            commands.next()
        }
    }

    /// Associate subsequent menu entries with the command that opened their popup.
    pub fn begin_menu(&mut self, owner: Option<A>, child: Option<A>) {
        self.menu_owner = owner;
        self.menu_child = child;
    }

    /// Keep split action and arrow hits in a single hover region.
    fn menu_row(&mut self, start: usize, child: Option<A>) {
        if start < self.hits.len() {
            self.menu_rows.push(MenuRow {
                hits: start..self.hits.len(),
                owner: self.menu_owner,
                child,
                panel_x: self.draw.clip.min.x,
            });
        }
    }

    /// Resolve a row through the topmost hit so overlapping popups occlude their parents.
    pub fn menu_entry(&self, point: Point) -> Option<(Option<A>, A, Option<A>)> {
        let index = self
            .hits
            .iter()
            .rposition(|(rect, _)| rect.contains(point))?;
        let row = self
            .menu_rows
            .iter()
            .find(|row| row.hits.contains(&index))?;
        Some((row.owner, self.hits[row.hits.end - 1].1, row.child))
    }

    /// Locate a child popup after edge-aware placement.
    pub fn menu_left(&self, owner: A) -> Option<i32>
    where
        A: PartialEq,
    {
        self.menu_rows
            .iter()
            .find(|row| row.owner == Some(owner))
            .map(|row| row.panel_x)
    }

    /// Register the visible part of a widget.
    pub fn hit(&mut self, mut rect: Rect, action: A) {
        rect.clip(self.draw.clip);
        self.hits.push((rect, action));
    }

    /// Retain the unclipped billboard extent for texture-coordinate hit testing.
    pub fn sprite(
        &mut self,
        bounds: Rect,
        source: std::sync::Arc<slate_core::FObjectThumbnail>,
        action: A,
    ) {
        self.draw.sprite(bounds, source.clone());
        self.sprites.push(FSpriteHitProxy {
            index: self.hits.len(),
            element: self.draw.elements.len() - 1,
            scene_clip: None,
            bounds,
            source,
        });
        self.hit(bounds, action);
    }

    /// Register a scene-rendered sprite for masked hit testing and hover legends.
    pub fn scene_sprite(
        &mut self,
        bounds: Rect,
        source: std::sync::Arc<slate_core::FObjectThumbnail>,
        action: A,
    ) {
        self.sprites.push(FSpriteHitProxy {
            index: self.hits.len(),
            element: self.draw.elements.len(),
            bounds,
            source,
            scene_clip: Some(self.draw.clip),
        });
        self.hit(bounds, action);
    }

    /// Walk the hit grid until the pointer reaches an opaque sprite or an ordinary widget.
    pub fn hit_test(
        &self,
        physical: Point,
        accepts: impl FnMut(Rect, &std::sync::Arc<slate_core::FObjectThumbnail>) -> bool,
    ) -> Option<A> {
        self.hit_index(physical, accepts)
            .map(|index| self.hits[index].1)
    }

    /// Let hover and click share the same transparent-pixel and occlusion decisions.
    fn hit_index(
        &self,
        physical: Point,
        mut accepts: impl FnMut(Rect, &std::sync::Arc<slate_core::FObjectThumbnail>) -> bool,
    ) -> Option<usize> {
        let point = self.transform.local(physical);
        self.hits
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, (bounds, _))| {
                if !bounds.contains(point) {
                    return None;
                }
                if let Some(sprite) = self.sprites.iter().find(|s| s.index == index)
                    && !accepts(self.transform.rect(sprite.bounds), &sprite.source)
                {
                    return None;
                }
                Some(index)
            })
    }

    /// Resolve the topmost interactive widget in reverse paint order.
    pub fn at(&self, point: Point) -> Option<A> {
        self.hits
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(point))
            .map(|(_, action)| *action)
    }

    /// Draw a button with matching hover, selection and input bounds.
    pub fn button(&mut self, rect: Rect, label: &str, action: A, selected: bool) {
        self.hit(rect, action);
        let hovered = rect.contains(self.pointer);
        if selected || hovered {
            self.draw
                .rounded(rect, if selected { ACCENT } else { Style::HOVER }, 3);
        }
        self.label(
            slate_core::layout::FMargin::symmetric(8, 0).inset(rect),
            label,
            slate_core::font::FSlateFontInfo::NORMAL,
            if hovered || selected { 0xffffff } else { FG },
        );
    }
}

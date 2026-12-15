use crate::{FG, Icon, MUTED, SCanvas};
use slate_core::font::FSlateFontInfo;
use slate_core::layout::{FMargin, SHorizontalBox, Slot};
use slate_core::{Rect, style::FStyleColors as Style};

#[derive(Clone, Copy)]
pub struct FToolBarStyle {
    pub icon: i32,
    pub background: FMargin,
    button: FMargin,
    slot: FMargin,
    arrow: i32,
    separator: i32,
    separator_padding: FMargin,
    viewport: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum EToolBarBlock {
    Standard,
    WithOptions,
    Mode,
    Start,
    Middle,
    Settings,
    EndSettings,
    ViewportSizing,
    MaximizeRestore,
    Raised,
    RaisedSpace,
    TransformSpace,
    Warning,
    Wrap,
}

impl FToolBarStyle {
    pub const SLIM: Self = Self {
        icon: 20,
        background: FMargin::symmetric(4, 6),
        button: FMargin::symmetric(8, 4),
        slot: FMargin::symmetric(4, 0),
        arrow: 16,
        separator: 2,
        separator_padding: FMargin::symmetric(4, -5),
        viewport: false,
    };
    pub const STATUS_BAR: Self = Self {
        icon: 16,
        background: FMargin::symmetric(4, 4),
        ..Self::SLIM
    };

    /// Measure the separator independently of any collapsed commands in its section.
    pub fn section_separator(self) -> Slot {
        let mut slot = Slot::auto(self.separator, self.icon);
        slot.padding = self.separator_padding;
        slot
    }

    pub const VIEWPORT_LAYOUT: Self = Self {
        icon: 32,
        ..Self::SLIM
    };
    pub const VIEWPORT: Self = Self {
        icon: 16,
        background: FMargin::symmetric(4, 4),
        button: FMargin::symmetric(4, 4),
        slot: FMargin::symmetric(0, 0),
        arrow: 6,
        separator: 1,
        separator_padding: FMargin::symmetric(4, 0),
        viewport: true,
    };

    /// Account for the standard combo style and its slim toolbar override.
    fn arrow_padding(self, kind: EToolBarBlock, split: bool, label: bool) -> FMargin {
        if self.viewport {
            let left = if split && !label {
                0
            } else if kind == EToolBarBlock::Raised {
                2
            } else {
                4
            };
            FMargin {
                left,
                ..FMargin::default()
            }
        } else if kind == EToolBarBlock::Mode {
            FMargin::symmetric(2, 2)
        } else {
            FMargin {
                left: 1,
                right: 2,
                ..FMargin::default()
            }
        }
    }

    /// Reserve the natural row height before individual commands are populated.
    pub const fn row_height(self) -> i32 {
        self.icon
            + self.button.top
            + self.button.bottom
            + self.background.top
            + self.background.bottom
    }

    /// Resolve content insets, slot margins and icon extent before measuring children.
    fn metrics(self, kind: EToolBarBlock, menu: bool) -> (FMargin, FMargin, i32, i32) {
        use EToolBarBlock as B;
        let zero = FMargin::default();
        match kind {
            B::RaisedSpace | B::TransformSpace => (
                zero,
                zero,
                if kind == B::TransformSpace { 20 } else { 16 },
                0,
            ),
            B::Wrap => (
                FMargin::symmetric(8, 4),
                FMargin {
                    left: 4,
                    right: -4,
                    top: -4,
                    bottom: -4,
                },
                8,
                8,
            ),
            B::Mode => (FMargin::symmetric(8, 1), FMargin::symmetric(10, 0), 16, 16),
            B::Start => (
                FMargin {
                    right: 6,
                    ..FMargin::symmetric(8, 2)
                },
                FMargin { left: 10, ..zero },
                self.icon,
                self.icon,
            ),
            B::Middle => (
                FMargin {
                    right: 6,
                    ..FMargin::symmetric(2, 2)
                },
                zero,
                self.icon,
                self.icon,
            ),
            B::EndSettings => (
                FMargin::symmetric(8, 2),
                FMargin {
                    left: 1,
                    right: 8,
                    ..zero
                },
                6,
                24,
            ),
            B::ViewportSizing => (
                FMargin::symmetric(5, 2),
                FMargin {
                    left: 4,
                    right: 1,
                    ..zero
                },
                6,
                20,
            ),
            B::MaximizeRestore => (
                FMargin {
                    left: 7,
                    right: 6,
                    ..FMargin::symmetric(0, 4)
                },
                FMargin { right: 4, ..zero },
                self.icon,
                self.icon,
            ),
            B::Settings => (
                FMargin::symmetric(
                    if self.viewport { 3 } else { 5 },
                    if self.viewport { 0 } else { 4 },
                ),
                zero,
                6,
                20,
            ),
            B::Raised | B::Warning => (
                self.button,
                FMargin {
                    left: 2,
                    right: 4,
                    ..zero
                },
                self.icon,
                self.icon,
            ),
            B::Standard if menu && self.viewport => (
                FMargin::symmetric(6, 4),
                FMargin::symmetric(4, 0),
                self.icon,
                self.icon,
            ),
            B::WithOptions => (self.button, zero, self.icon, self.icon),
            B::Standard if menu => (self.button, zero, self.icon, self.icon),
            B::Standard => (self.button, self.slot, self.icon, self.icon),
        }
    }
}

struct Block<A> {
    slot: Slot,
    fractional_width: f32,
    kind: EToolBarBlock,
    padding: FMargin,
    icon_width: i32,
    icon_height: i32,
    gap: i32,
    icon: Option<Icon>,
    label: String,
    action: Option<A>,
    toggle: Option<A>,
    menu: bool,
    active: bool,
}

pub struct SMultiBoxWidget<A> {
    style: FToolBarStyle,
    transform: slate_core::FSlateLayoutTransform,
    blocks: Vec<Block<A>>,
}

impl<A: Copy> SMultiBoxWidget<A> {
    /// Start a toolbar using the chosen Starship metrics.
    pub fn new(style: FToolBarStyle, transform: slate_core::FSlateLayoutTransform) -> Self {
        Self {
            style,
            transform,
            blocks: Vec::new(),
        }
    }

    /// Append a command using the default toolbar button style.
    pub fn button(
        &mut self,
        icon: Option<Icon>,
        label: &str,
        action: Option<A>,
        menu: bool,
        active: bool,
    ) {
        self.styled_button(EToolBarBlock::Standard, icon, label, action, menu, active);
    }

    /// Measure a command using its style override and the actual font advance.
    pub fn styled_button(
        &mut self,
        kind: EToolBarBlock,
        icon: Option<Icon>,
        label: &str,
        action: Option<A>,
        menu: bool,
        active: bool,
    ) {
        let (padding, margin, w, h) = self.style.metrics(kind, menu);
        let mut width = if icon.is_some()
            || matches!(
                kind,
                EToolBarBlock::RaisedSpace | EToolBarBlock::TransformSpace
            ) {
            w
        } else {
            0
        };
        let gap = if kind == EToolBarBlock::Mode { 6 } else { 4 };
        if !label.is_empty() {
            if icon.is_some() {
                width += gap;
            }
            width += self
                .transform
                .measure(label, FSlateFontInfo::NORMAL)
                .map_or(0, |m| m.0);
        }
        if menu {
            let margin = self.style.arrow_padding(kind, false, !label.is_empty());
            width += self.style.arrow + margin.left + margin.right;
        }
        let mut slot = Slot::auto(
            width + padding.left + padding.right,
            h + padding.top + padding.bottom,
        );
        slot.padding = margin;
        let measured = self
            .transform
            .text_width(label, FSlateFontInfo::NORMAL)
            .unwrap_or_default();
        self.blocks.push(Block {
            slot,
            fractional_width: measured - measured.ceil(),
            kind,
            padding,
            icon_width: w,
            icon_height: h,
            gap,
            icon,
            label: label.into(),
            action,
            toggle: None,
            menu,
            active,
        });
    }

    /// Place the toggle and its combo in a single clipping slot with separate hit targets.
    pub fn raised_split(&mut self, icon: Icon, label: &str, toggle: A, menu: A, active: bool) {
        let kind = EToolBarBlock::Raised;
        let (padding, margin, w, h) = self.style.metrics(kind, true);
        let arrow = self.style.arrow_padding(kind, true, !label.is_empty());
        let gap = padding.right + padding.left;
        let text = if label.is_empty() {
            0
        } else {
            self.transform
                .measure(label, FSlateFontInfo::NORMAL)
                .map_or(0, |m| m.0)
        };
        let width = w + 2 * gap + text + arrow.left + self.style.arrow + arrow.right;
        let mut slot = Slot::auto(width, h + padding.top + padding.bottom);
        slot.padding = margin;
        let measured = self
            .transform
            .text_width(label, FSlateFontInfo::NORMAL)
            .unwrap_or_default();
        self.blocks.push(Block {
            slot,
            fractional_width: measured - measured.ceil(),
            kind,
            padding,
            icon_width: w,
            icon_height: h,
            gap,
            icon: Some(icon),
            label: label.into(),
            action: Some(menu),
            toggle: Some(toggle),
            menu: true,
            active,
        });
    }

    /// Reserve the parent style's trailing gap for a visible group of raised commands.
    pub fn raised_children_space(&mut self, transform_tools: bool) {
        let kind = if transform_tools {
            EToolBarBlock::TransformSpace
        } else {
            EToolBarBlock::RaisedSpace
        };
        self.styled_button(kind, None, "", None, false, false);
    }

    /// Insert a padded separator or a flexible spacer between groups.
    pub fn divider(&mut self, flexible: bool) {
        let slot = if flexible {
            Slot::fill(1)
        } else {
            self.style.section_separator()
        };
        self.blocks.push(Block {
            slot,
            kind: EToolBarBlock::Standard,
            fractional_width: 0.,
            padding: FMargin::default(),
            icon_width: 0,
            icon_height: 0,
            gap: 0,
            icon: None,
            label: String::new(),
            action: None,
            toggle: None,
            menu: false,
            active: false,
        });
    }

    /// Reserve fixed controls and move lower priority commands into the wrap menu.
    pub fn clip_horizontal(
        &mut self,
        width: i32,
        wrap: A,
        priority: impl Fn(A) -> i32,
    ) -> Vec<(A, bool)>
    where
        A: PartialEq,
    {
        if self.compute_desired_size().x <= width {
            return Vec::new();
        }
        let count = self.blocks.len();
        self.styled_button(
            EToolBarBlock::Wrap,
            Some(Icon::ExpandToolbar),
            "",
            Some(wrap),
            false,
            false,
        );
        let mut total = self.style.background.left + self.style.background.right;
        let mut candidates = Vec::new();
        for (index, block) in self.blocks.iter().enumerate() {
            let size = block.slot.compute_desired_size().x;
            if matches!(
                block.kind,
                EToolBarBlock::Warning
                    | EToolBarBlock::Wrap
                    | EToolBarBlock::ViewportSizing
                    | EToolBarBlock::MaximizeRestore
            ) || block.slot.stretch != 0
            {
                total += size;
            } else {
                let rank = if matches!(
                    block.kind,
                    EToolBarBlock::RaisedSpace | EToolBarBlock::TransformSpace
                ) {
                    -100
                } else {
                    block.action.map_or(0, &priority)
                };
                candidates.push((std::cmp::Reverse(rank), index, size));
            }
        }
        candidates.sort_by_key(|item| item.0);
        let mut hidden = vec![false; count + 1];
        // Only hidden commands require a second pass with the wrap button reserved.
        let wrap_width = self.blocks[count].slot.compute_desired_size().x;
        for reserve in [false, true] {
            let mut used = if reserve { total } else { total - wrap_width };
            let mut needs_wrap = false;
            for &(_, index, size) in &candidates {
                used += size;
                hidden[index] = used > width;
                needs_wrap |= hidden[index] && self.blocks[index].action.is_some();
            }
            if !needs_wrap {
                break;
            }
        }
        let mut overflow = Vec::new();
        let mut index = 0;
        self.blocks.retain(|block| {
            let clip = hidden[index];
            index += 1;
            if clip {
                for action in [block.toggle, block.action].into_iter().flatten() {
                    if !overflow.iter().any(|(a, _)| *a == action) {
                        overflow.push((action, block.active));
                    }
                }
            }
            !clip
        });
        overflow.retain(|(a, _)| {
            !self
                .blocks
                .iter()
                .any(|block| block.action == Some(*a) || block.toggle == Some(*a))
        });
        if overflow.is_empty() {
            self.blocks.pop();
        }
        overflow
    }

    /// Include the background border in the toolbar's natural extent.
    pub fn compute_desired_size(&self) -> slate_core::Point {
        let slots: Vec<_> = self.blocks.iter().map(|b| b.slot).collect();
        let size = SHorizontalBox::compute_desired_size(&slots);
        let mut outer = Slot::auto(size.x, size.y);
        outer.padding = self.style.background;
        outer.compute_desired_size()
    }

    /// Arrange independent auto-width toolbars with their own background padding.
    pub fn paint_groups(ui: &mut SCanvas<A>, area: Rect, bars: &[Self]) {
        let slots: Vec<_> = bars
            .iter()
            .map(|bar| {
                let size = bar.compute_desired_size();
                Slot::auto(size.x, size.y)
            })
            .collect();
        let widths = bars
            .iter()
            .map(|bar| bar.blocks.iter().map(|block| block.fractional_width).sum())
            .collect::<Vec<f32>>();
        let children = SHorizontalBox::arrange_horizontal(area, &slots, &widths);
        for (bar, child) in bars.iter().zip(children) {
            let mut rect = child.rect;
            if rect.min.x >= area.max.x {
                break;
            }
            rect.max.x = rect.max.x.min(area.max.x);
            let first = ui.draw.elements.len();
            bar.paint(ui, rect);
            ui.draw.position_elements(first, [child.leading, 0.]);
        }
    }

    /// Paint and register each command from its arranged child geometry.
    pub fn paint(&self, ui: &mut SCanvas<A>, r: Rect) {
        self.paint_width(ui, r, 0.);
    }

    /// Preserve the parent allocation when a spacer right-aligns the last commands.
    pub fn paint_width(&self, ui: &mut SCanvas<A>, r: Rect, width_remainder: f32) {
        let slots: Vec<_> = self.blocks.iter().map(|b| b.slot).collect();
        let fractions: Vec<_> = self.blocks.iter().map(|b| b.fractional_width).collect();
        let body = self.style.background.inset(r);
        let saved = ui.draw.clip;
        let children = SHorizontalBox::arrange_width(body, &slots, &fractions, width_remainder);
        for (block, child) in self.blocks.iter().zip(children) {
            let rect = child.rect;
            let background_start = ui.draw.elements.len();
            if rect.max.x > body.max.x && block.kind != EToolBarBlock::Wrap {
                break;
            }
            if block.icon.is_none() && block.label.is_empty() {
                if block.slot.stretch == 0 && block.kind == EToolBarBlock::Standard {
                    ui.draw.fill(
                        rect,
                        if self.style.viewport {
                            Style::HOVER
                        } else {
                            Style::RECESSED
                        },
                    );
                }
                ui.draw.arrange_elements(background_start, child);
                continue;
            }
            let mut clip = rect;
            clip.clip(saved);
            ui.draw.set_clip(clip);
            let hovered = clip.contains(ui.pointer);
            if let Some(toggle) = block.toggle {
                let mut left = rect;
                left.max.x =
                    left.min.x + block.padding.left + block.icon_width + block.padding.right;
                clip.min.x = clip.min.x.max(left.max.x);
                left.clip(saved);
                ui.hit(left, toggle);
            }
            if let Some(action) = block.action {
                ui.hit(clip, action);
            }
            use EToolBarBlock as B;
            let grouped = matches!(
                block.kind,
                B::Start | B::Middle | B::EndSettings | B::ViewportSizing | B::MaximizeRestore
            );
            if matches!(block.kind, B::Warning | B::Wrap)
                || grouped
                || block.kind == B::Mode
                || block.menu && self.style.viewport && block.kind != B::Raised
            {
                let color = if hovered && block.icon.is_none() {
                    Style::HOVER
                } else {
                    Style::DROPDOWN
                };
                let mut background = rect;
                if matches!(block.kind, B::Start | B::Middle | B::ViewportSizing) {
                    background.max.x += 4;
                }
                if matches!(block.kind, B::Middle | B::EndSettings | B::MaximizeRestore) {
                    background.min.x -= 4;
                }
                if block.kind == B::Warning {
                    let tint = if hovered {
                        let mut c =
                            ue_core::color::FLinearColor::from_bgra(Style::WARNING.to_le_bytes());
                        for channel in &mut c.0[..3] {
                            *channel *= 1.5;
                        }
                        u32::from_le_bytes(c.to_bgra())
                    } else {
                        Style::WARNING
                    };
                    let tint = if block.action.is_none() {
                        Style::disabled(tint, Style::PANEL)
                    } else {
                        tint
                    };
                    ui.draw.rounded(background, tint, 5);
                } else if block.kind == B::Mode {
                    let border = if hovered {
                        Style::HOVER
                    } else {
                        Style::INPUT_OUTLINE
                    };
                    ui.draw
                        .outlined_box(background, Style::INPUT, border, 4., 1.);
                } else {
                    ui.draw
                        .rounded(background, color, if self.style.viewport { 5 } else { 4 });
                }
            }
            if hovered && block.icon.is_none() && !block.menu {
                ui.draw.rounded(rect, Style::HOVER, 4);
            }
            ui.draw.arrange_elements(background_start, child);
            ui.draw.clip_to_slot(background_start, rect, saved);
            let fg = if block.kind == B::Warning {
                if block.action.is_none() {
                    Style::disabled(
                        Style::FOREGROUND_INVERTED,
                        Style::disabled(Style::WARNING, Style::PANEL),
                    )
                } else {
                    Style::FOREGROUND_INVERTED
                }
            } else if block.action.is_none()
                && matches!(block.kind, B::Middle | B::Start | B::EndSettings)
            {
                Style::disabled(FG, Style::DROPDOWN)
            } else if block.action.is_none() && self.style.viewport {
                MUTED
            } else if hovered {
                0xffffff
            } else if self.style.viewport
                && (matches!(block.kind, B::ViewportSizing | B::MaximizeRestore)
                    || block.menu && block.kind == B::Standard)
            {
                Style::FOREGROUND_HEADER
            } else {
                FG
            };
            let content_start = ui.draw.elements.len();
            let center = rect.min.y + rect.height() / 2;
            let mut x = rect.min.x + block.padding.left;
            if let Some(icon) = block.icon {
                let tint = if block.kind == B::Mode {
                    // The mode switcher uses an unmodulated image inside its custom combo content.
                    0xffffff
                } else if block.active {
                    Style::ACCENT_BLUE
                } else if matches!(icon, Icon::Play) {
                    Style::ACCENT_GREEN
                } else {
                    fg
                };
                if hovered {
                    let radius = if self.style.viewport { 5 } else { 4 };
                    let mut button = rect;
                    if block.menu || !block.label.is_empty() {
                        button.max.x = (x + block.icon_width + block.padding.right).min(rect.max.x);
                    }
                    let fill = if block.kind == B::Warning {
                        Style::WARNING
                    } else {
                        Style::HOVER
                    };
                    ui.draw.rounded(button, fill, radius);
                    ui.hover_icon(rect, icon, tint);
                }
                ui.brush(
                    x + block.icon_width / 2,
                    center,
                    icon,
                    tint,
                    Some(block.icon_height),
                );
                x += block.icon_width + block.gap;
            }
            ui.draw
                .position_elements(content_start, [child.leading, 0.]);
            let mut end = rect.max.x;
            if block.menu {
                let pad = self.style.arrow_padding(
                    block.kind,
                    block.toggle.is_some(),
                    !block.label.is_empty(),
                );
                end -= block.padding.right + pad.right;
                let small = self.style.viewport;
                let arrow_start = ui.draw.elements.len();
                ui.icon(
                    end - self.style.arrow / 2,
                    center,
                    if small {
                        Icon::SmallChevron
                    } else {
                        Icon::ComboArrow
                    },
                    fg,
                );
                ui.draw.position_elements(arrow_start, [child.trailing, 0.]);
                end -= self.style.arrow + pad.left;
            }
            if !block.label.is_empty() {
                let text_start = ui.draw.elements.len();
                let bounds = Rect::new(x, rect.min.y, end, rect.max.y);
                if self.style.viewport {
                    ui.centered_label(bounds, &block.label, FSlateFontInfo::NORMAL, fg);
                } else {
                    ui.label(bounds, &block.label, FSlateFontInfo::NORMAL, fg);
                }
                ui.draw.position_elements(text_start, [child.leading, 0.]);
            }
            ui.draw.set_clip(saved);
        }
    }
}

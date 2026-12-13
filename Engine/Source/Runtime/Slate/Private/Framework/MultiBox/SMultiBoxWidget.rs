use crate::{FG, Icon, MUTED, SCanvas};
use slate_core::font::FSlateFontInfo;
use slate_core::layout::{FMargin, SHorizontalBox, Slot};
use slate_core::{Rect, style::FStyleColors as Style};

#[derive(Clone, Copy)]
pub struct FToolBarStyle {
    pub icon: i32,
    pub background: FMargin,
    pub button: FMargin,
    pub arrow: i32,
    pub separator: i32,
}

impl FToolBarStyle {
    pub const SLIM: Self = Self {
        icon: 20,
        background: FMargin::symmetric(4, 6),
        button: FMargin::symmetric(8, 4),
        arrow: 11,
        separator: 2,
    };
    pub const VIEWPORT: Self = Self {
        icon: 16,
        background: FMargin::symmetric(4, 4),
        button: FMargin::symmetric(6, 4),
        arrow: 10,
        separator: 1,
    };
}

struct Block<A> {
    slot: Slot,
    icon: Option<Icon>,
    label: String,
    action: Option<A>,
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

    /// Measure a command from its icon, caption, menu indicator and content padding.
    pub fn button(
        &mut self,
        icon: Option<Icon>,
        label: &str,
        action: Option<A>,
        menu: bool,
        active: bool,
    ) {
        let s = self.style;
        let mut width = if icon.is_some() { s.icon } else { 0 };
        if !label.is_empty() {
            if icon.is_some() {
                width += 4;
            }
            width += self
                .transform
                .measure(label, FSlateFontInfo::NORMAL)
                .map_or(0, |m| m.0);
        }
        if menu {
            width += s.arrow;
        }
        let pad = if !menu && s.icon == 16 {
            4
        } else {
            s.button.left
        };
        let mut slot = Slot::auto(width + 2 * pad, s.icon + s.button.top + s.button.bottom);
        if s.icon == 20 && !menu {
            slot.padding = FMargin::symmetric(4, 0);
        }
        self.blocks.push(Block {
            slot,
            icon,
            label: label.into(),
            action,
            menu,
            active,
        });
    }

    /// Insert a padded separator or a flexible spacer between groups.
    pub fn divider(&mut self, flexible: bool) {
        let mut slot = if flexible {
            Slot::fill(1)
        } else {
            Slot::auto(self.style.separator, self.style.icon)
        };
        slot.padding = FMargin::symmetric(4, if self.style.icon == 20 { -5 } else { 0 });
        self.blocks.push(Block {
            slot,
            icon: None,
            label: String::new(),
            action: None,
            menu: false,
            active: false,
        });
    }

    /// Include the background border in the toolbar's natural extent.
    pub fn compute_desired_size(&self) -> slate_core::Point {
        let slots: Vec<_> = self.blocks.iter().map(|b| b.slot).collect();
        let size = SHorizontalBox::compute_desired_size(&slots);
        let mut outer = Slot::auto(size.x, size.y);
        outer.padding = self.style.background;
        outer.compute_desired_size()
    }

    /// Paint and register each command from its arranged child geometry.
    pub fn paint(&self, ui: &mut SCanvas<A>, r: Rect) {
        let slots: Vec<_> = self.blocks.iter().map(|b| b.slot).collect();
        let body = self.style.background.inset(r);
        let saved = ui.draw.clip;
        for (block, rect) in self
            .blocks
            .iter()
            .zip(SHorizontalBox::on_arrange_children(body, &slots))
        {
            if rect.max.x > body.max.x {
                break;
            }
            if block.icon.is_none() && block.label.is_empty() {
                if block.slot.stretch == 0 {
                    ui.draw.fill(rect, Style::RECESSED);
                }
                continue;
            }
            let mut clip = rect;
            clip.clip(saved);
            ui.draw.set_clip(clip);
            let hovered = block.action.is_some() && clip.contains(ui.pointer);
            if let Some(action) = block.action {
                ui.hit(rect, action);
            }
            if hovered || block.menu && self.style.icon == 16 {
                ui.draw.rounded(
                    rect,
                    if hovered {
                        Style::HOVER
                    } else {
                        Style::DROPDOWN
                    },
                    4,
                );
            }
            let fg = if block.action.is_none() {
                MUTED
            } else if hovered {
                0xffffff
            } else {
                FG
            };
            let center = rect.min.y + rect.height() / 2;
            let mut x = rect.min.x
                + if !block.menu && self.style.icon == 16 {
                    4
                } else {
                    self.style.button.left
                };
            if let Some(icon) = block.icon {
                let tint = if block.active {
                    0x00bcff
                } else if matches!(icon, Icon::Play) {
                    Style::ACCENT_GREEN
                } else {
                    fg
                };
                ui.brush(
                    x + self.style.icon / 2,
                    center,
                    icon,
                    tint,
                    Some(self.style.icon),
                );
                x += self.style.icon + 4;
            }
            let mut end = rect.max.x;
            if block.menu {
                end -= self.style.button.right;
                let small = self.style.icon == 16;
                ui.icon(
                    end - if small { 3 } else { 6 },
                    center,
                    if small {
                        Icon::SmallChevron
                    } else {
                        Icon::Chevron
                    },
                    fg,
                );
                end -= self.style.arrow;
            }
            if !block.label.is_empty() {
                ui.label(
                    Rect::new(x, rect.min.y, end, rect.max.y),
                    &block.label,
                    FSlateFontInfo::NORMAL,
                    fg,
                );
            }
            ui.draw.set_clip(saved);
        }
    }
}

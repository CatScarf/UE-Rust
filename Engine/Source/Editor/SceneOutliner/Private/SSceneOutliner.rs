use slate_core::FText;
pub use tool_widgets::SFilterSearchBox;
#[path = "ActorHierarchy.rs"]
mod hierarchy;
pub use hierarchy::{EOutlinerColumn, FActorHierarchy, Item, Row};
use slate::{FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::layout::{FMargin, SHorizontalBox, SVerticalBox, Slot};
use slate_core::{Rect, style::FStyleColors as Style};

#[derive(Clone, Copy, Default)]
pub struct FOutlinerScroll {
    pub offset: i32,
    pub reveal: Option<Item>,
}

pub struct FOutlinerActions<'a, A> {
    pub create_folder: A,
    pub select_folder: fn([u32; 4]) -> A,
    pub rename: Option<(Item, &'a slate::SInlineEditableTextBlock, A)>,
    pub search: A,
    pub clear: A,
    pub collapse: A,
    pub filter: A,
    pub settings: A,
    pub label: A,
    pub kind: A,
    pub history: A,
    pub resize: fn([i32; 2]) -> A,
}

pub struct SSceneOutliner<'a> {
    pub height_remainder: f32,
    pub width_remainder: f32,
    pub hierarchy: &'a FActorHierarchy,
    pub world: &'a ue_engine::UWorld,
    pub selected: Option<usize>,
    pub folder: Option<[u32; 4]>,
    pub dirty_folders: &'a std::collections::BTreeMap<[u32; 4], usize>,
    pub earlier: &'a [usize],
    pub dirty_actors: &'a std::collections::BTreeMap<usize, usize>,
    pub scroll: FOutlinerScroll,
    pub search: &'a slate::SSearchBox,
    pub label_share: f32,
    pub collapsed: bool,
    pub drawable_only: bool,
    pub selected_only: bool,
    pub stack_headers: bool,
}

impl SSceneOutliner<'_> {
    /// Resolve the type column for a native descriptor or a transient actor.
    fn kind(&self, i: usize) -> &str {
        self.world
            .partition
            .as_ref()
            .map_or("Box", |p| p.actors[i].class.as_str())
    }

    /// Share the hierarchy and filters with keyboard navigation.
    pub fn rows(&self) -> Vec<Row> {
        let selected = |i| self.is_selected(i);
        self.hierarchy.rows_for(
            self.world,
            self.search.text(),
            self.drawable_only,
            self.selected_only.then_some(&selected),
        )
    }

    /// Include the active actor and earlier members of the same selection.
    fn is_selected(&self, i: usize) -> bool {
        self.selected == Some(i) || self.earlier.contains(&i)
    }

    /// Select matching actors without selecting their structural ancestors.
    pub fn matching_actors(&self) -> Vec<usize> {
        let query = self.search.text().to_lowercase();
        self.rows()
            .into_iter()
            .filter_map(|row| {
                let Item::Actor(i) = row.item else {
                    return None;
                };
                let actor = &self.world.actors[i];
                let kind = self.kind(i);
                let label =
                    format!("{} {kind} {}", actor.label, FText::class_name(kind)).to_lowercase();
                (self.world.editor_visibility(i) != Some(false)
                    && (!self.selected_only || self.is_selected(i))
                    && (!self.drawable_only || self.world.has_bounds(i))
                    && query.split_whitespace().all(|term| label.contains(term)))
                .then_some(i)
            })
            .collect()
    }

    /// Resolve native actor class brushes and use the common actor style for unregistered subclasses.
    fn class_icon<A: Copy>(ui: &mut SCanvas<A>, kind: &str, x: i32, y: i32) {
        use slate_core::app_style::FAppStyle;
        let key = FAppStyle::actor_icon_key(kind);
        let brush = FAppStyle::brush(key);
        if let Some(brush) = brush {
            let half = brush.size / 2;
            let bounds = Rect::new(
                x - half,
                y - half,
                x - half + brush.size,
                y - half + brush.size,
            );
            let tint = ui.icon_highlight(bounds, slate::Icon::Class(key), FG);
            ui.draw.elements.push((
                ui.draw.clip,
                slate_core::FSlateDrawElement::Brush(bounds, brush, tint),
            ));
        }
    }

    /// Arrange the primary column with the tree metrics shared by world, folder and actor labels.
    fn primary(column: Rect, depth: i32, actor: bool) -> [Rect; 3] {
        let mut arrow = slate::SExpanderArrow { depth, indent: 12 }.slot();
        arrow.padding.left += 6;
        let mut icon = Slot::auto(16, 16);
        icon.vertical = slate_core::layout::Align::Center;
        icon.padding = FMargin {
            left: 0,
            top: 1,
            right: 6,
            bottom: 1,
        };
        let mut text = Slot::fill(1);
        if !actor {
            text.padding = FMargin::symmetric(0, 2);
        }
        let cells = SHorizontalBox::on_arrange_children(column, &[arrow, icon, text]);
        [cells[0], cells[1], cells[2]]
    }

    /// Alternate by the tree index so partial scrolling preserves each row's brush.
    fn row_color(index: usize, selected: bool, hovered: bool) -> slate_core::Color {
        if selected {
            Style::SELECT
        } else if hovered {
            Style::SELECT_HOVER
        } else if index.is_multiple_of(2) {
            Style::RECESSED
        } else {
            Style::BACKGROUND
        }
    }

    /// Choose the style brush matching the actor's visibility state.
    fn eye<A: Copy>(ui: &mut SCanvas<A>, cell: Rect, visible: bool) {
        let icon = if visible {
            slate::Icon::Eye
        } else {
            slate::Icon::Hidden
        };
        let color = ui.icon_highlight(cell, icon, if visible { FG } else { MUTED });
        ui.icon(
            cell.min.x + cell.width() / 2,
            cell.min.y + cell.height() / 2,
            icon,
            color,
        );
    }

    /// Reveal a selected item below any ancestor rows pinned above it.
    fn arrange(
        &self,
        r: Rect,
        rows: &[Row],
        transform: slate_core::FSlateLayoutTransform,
    ) -> (Vec<Rect>, slate::SScrollBar) {
        let compact = self.world.partition.is_some();
        let row_height = if compact { 20 } else { 23 };
        let footer = transform
            .measure("0", slate_core::font::FSlateFontInfo::NORMAL)
            .map_or(
                i32::from(slate_core::font::FSlateFontInfo::NORMAL.pixels()),
                |m| m.1,
            )
            + 2 * 9;
        let field_height = slate::SSearchBox::desired_height(transform, true);
        let filter_height =
            slate::SComboButton::simple_icon("Icons.Filter", true, FMargin::symmetric(1, 0))
                .slot()
                .desired
                .y;
        let mut filters = Slot::auto(0, field_height.max(filter_height));
        filters.padding = FMargin {
            left: 8,
            top: 8,
            right: 8,
            bottom: 4,
        };
        let mut columns = Slot::auto(0, slate::SHeaderRow::LABEL_HEIGHT);
        columns.padding.bottom = slate::SHeaderRow::HORIZONTAL_SEPARATOR;
        // Reserve the filter bar's bottom margin even when it has no active chips.
        columns.padding.top = 4;
        let bands = SVerticalBox::on_arrange_children(
            r,
            &[
                filters,
                columns,
                Slot::auto(0, row_height),
                Slot::fill(1),
                Slot::auto(0, footer),
            ],
        );

        let mut body = bands[3];
        body.max.y = body.max.y.min(r.max.y).max(body.min.y);
        let mut offset = self.scroll.offset;
        let count = if self.collapsed { 0 } else { rows.len() };
        if let Some(id) = self.scroll.reveal
            && let Some(index) = rows.iter().position(|row| row.item == id)
        {
            let world = if self.stack_headers { 0 } else { row_height };
            let height = body.height() + world;
            let top = index as i32 * row_height + world;
            let slots = (height / row_height).saturating_sub(1).max(0);
            let depth = if self.stack_headers {
                rows[index].depth.min(slots)
            } else {
                0
            };
            let reserve = depth * row_height;
            if top < offset + reserve || top + row_height > offset + height {
                offset = top - reserve.max((height - row_height).max(0) / 2);
            }
        }
        let mut tree = body;
        tree.min.y = bands[2].min.y;
        let bar = slate::SScrollBar::vertical(tree, (1 + count as i32) * row_height, offset);
        (bands, bar)
    }

    /// Resolve the current thumb after filtering, resizing or selecting an actor.
    pub fn scrollbar(
        &self,
        r: Rect,
        transform: slate_core::FSlateLayoutTransform,
    ) -> slate::SScrollBar {
        self.arrange(r, &self.rows(), transform).1
    }

    /// Arrange the filter bar and paint visible hierarchy rows inside the dock.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        [select, toggle]: [fn(usize) -> A; 2],
        scroll: A,
        actions: FOutlinerActions<'_, A>,
        branch: [fn(Item) -> A; 2],
    ) {
        let (x, right) = (r.min.x, r.max.x);
        let rows = self.rows();
        let compact = self.world.partition.is_some();
        let (bands, bar) = self.arrange(r, &rows, ui.transform);
        let row_height = bands[2].height();

        let header = bands[1].min.y;
        let start_y = bands[3].min.y;
        ui.draw.set_clip(r);
        ui.draw.fill(r, PANEL);
        let extra = compact && r.width() > 210;
        let filter =
            slate::SComboButton::simple_icon("Icons.Filter", true, FMargin::symmetric(1, 0));
        let folder = slate::SComboButton::simple_icon(
            "SceneOutliner.NewFolderIcon",
            false,
            FMargin::symmetric(4, 2),
        );
        let settings =
            slate::SComboButton::simple_icon("Icons.Settings", false, FMargin::default());
        let mut toggle_slot = filter.slot();
        toggle_slot.padding.right = 2;
        let mut slots = vec![toggle_slot, Slot::fill(1)];
        if extra {
            let mut add = folder.slot();
            add.padding.left = 4;
            slots.extend([add, settings.slot()]);
        }
        let controls = SHorizontalBox::on_arrange_children(bands[0], &slots);
        let paint_control = |ui: &mut SCanvas<A>,
                             button: &slate::SComboButton,
                             cell: Rect,
                             action: Option<A>,
                             selected| {
            let first = ui.draw.elements.len();
            button.paint(ui, cell, action, selected);
            let center = (bands[0].min.y + bands[0].max.y) as f32 * 0.5;
            let child = (cell.min.y + cell.max.y) as f32 * 0.5;
            ui.draw.position_elements(first, [0., center - child]);
        };
        paint_control(
            ui,
            &filter,
            controls[0],
            Some(actions.filter),
            self.drawable_only,
        );
        if extra {
            paint_control(
                ui,
                &folder,
                controls[2],
                self.world.partition.as_ref().map(|_| actions.create_folder),
                false,
            );
            paint_control(ui, &settings, controls[3], Some(actions.settings), false);
        }
        self.search.paint_filter(
            ui,
            controls[1],
            FText::localized("SSceneOutliner", "FilterSearch", "Search..."),
            [actions.search, actions.clear, actions.history],
        );
        ui.draw.fill(bands[1], HEADER);
        slate::SHeaderRow::separator(ui, bands[1]);
        let external = self
            .world
            .partition
            .as_ref()
            .filter(|p| p.persistent_level.is_none());
        let package_columns = extra && external.is_some();
        let count = if package_columns { 3 } else { 1 };
        let gutters =
            SHorizontalBox::on_arrange_children(bands[1], &[Slot::auto(24, 24); 3][..count]);
        let pad = gutters[count - 1].max.x - x;
        let center = |cell: Rect| cell.min.x + cell.width() / 2;
        let icons = [
            slate::Icon::Eye,
            slate::Icon::PackageBadge(true),
            slate::Icon::Unpinned,
        ];
        for (cell, icon) in gutters.iter().zip(icons) {
            let tint = ui.icon_highlight(*cell, icon, FG);
            ui.icon(center(*cell), cell.min.y + cell.height() / 2, icon, tint);
            if cell.min.x > x {
                ui.draw.fill(
                    Rect::new(cell.min.x, header, cell.min.x + 1, cell.max.y),
                    slate::RECESSED,
                );
            }
        }
        let font = slate_core::font::FSlateFontInfo::NORMAL;
        let right = if bar.range > 0 {
            bar.track.min.x
        } else {
            right
        };
        let left = (x + pad).min(right);
        let fill_area = Rect::new(left, header, right, bands[1].max.y);
        let row = slate::SHeaderRow::arrange_fractional(
            fill_area,
            self.label_share,
            self.width_remainder,
        );
        ui.draw.fill(fill_area, slate::RECESSED);
        let divider = row.columns.first.max.x;
        let type_start = row.columns.second.min.x;
        let split = slate::SHeaderRow::cell_boundary(
            Rect::new(left, header, right, start_y),
            self.label_share,
        );
        let body_type = split.round() as i32;
        let column_origin = split - body_type as f32;
        for (key, action, title, edge, end, trailing) in [
            (
                EOutlinerColumn::Label,
                actions.label,
                FText::localized(
                    "SceneOutlinerPublicTypes",
                    "ItemLabelColumnName",
                    "Item Label",
                ),
                left,
                divider,
                row.fill_remainders[0],
            ),
            (
                EOutlinerColumn::Type,
                actions.kind,
                FText::localized("SceneOutlinerPublicTypes", "TypeColumnName", "Type"),
                type_start,
                right,
                row.fill_remainders[1],
            ),
        ] {
            let bounds = Rect::new(edge, header, end, bands[1].max.y);
            ui.hit(bounds, action);
            let background = if bounds.contains(ui.pointer) {
                slate_core::style::FStyleColors::DROPDOWN
            } else {
                HEADER
            };
            let first = ui.draw.elements.len();
            ui.draw.fill(bounds, background);
            ui.draw.arrange_range(first..first + 1, 0., trailing);
            let indicator = self.hierarchy.sort_indicator(key);
            let mut label = Slot::fill(1);
            let inset = slate::SHeaderRow::CONTENT_PADDING;
            label.padding.left = inset.round() as i32;
            let slots = SHorizontalBox::on_arrange_children(
                bounds,
                &[
                    label,
                    Slot::auto(if indicator.is_some() { 12 } else { 0 }, 12),
                ],
            );
            let first = ui.draw.elements.len();
            ui.label(slots[0], title, font, FG);
            ui.draw
                .position_elements(first, [inset - inset.round(), 0.]);
            if let Some(descending) = indicator {
                ui.icon(
                    slots[1].min.x + slots[1].width() / 2,
                    header + bounds.height() / 2,
                    slate::Icon::SortDescending(descending),
                    FG,
                );
            }
        }
        ui.draw.fill(
            Rect::new(left - 1, header, left, bands[1].max.y),
            slate::RECESSED,
        );
        row.paint_handle(ui, actions.resize);
        let tree_start = ui.draw.elements.len();
        let tree_top = start_y - row_height;
        let world_scroll = if self.stack_headers {
            0
        } else {
            bar.offset.min(row_height)
        };
        let start_y = start_y - world_scroll;
        ui.draw
            .set_clip(Rect::new(x, tree_top, right, bar.track.max.y));
        if start_y > tree_top {
            let title = self.world.map_name.as_deref().unwrap_or("Untitled");
            let root = Rect::new(x, start_y - row_height, right, start_y);
            ui.hit(root, actions.collapse);
            let root_color = Self::row_color(0, false, root.contains(ui.pointer));
            ui.draw.fill(root, root_color);
            let [arrow, icon, label] =
                Self::primary(Rect::new(left, root.min.y, divider, root.max.y), 0, false);
            slate::SExpanderArrow::paint(
                ui,
                arrow,
                !self.collapsed,
                false,
                actions.collapse,
                title,
            );
            ui.captioned_icon(icon, slate::Icon::Map, FG, title);
            let name = format!(
                "{title} {}",
                FText::localized("SceneOutliner_WorldTreeItem", "EditorPostfix", "(Editor)")
            );
            ui.label(label, &name, font, FG);
            if extra {
                let first = ui.draw.elements.len();
                ui.label(
                    Rect::new(body_type + 8, root.min.y, right, start_y),
                    FText::localized("SceneOutlinerActorInfoColumn", "WorldTypeName", "World"),
                    font,
                    Style::subdued(FG, root_color),
                );
                ui.draw.position_elements(first, [column_origin, 0.]);
            }
        }
        let offset = bar.offset - world_scroll;
        let start = (offset / row_height) as usize;
        let remainder = offset % row_height;
        let body_top = start_y.max(tree_top);
        let available = (bar.track.max.y - body_top).max(0);
        let slots = if self.stack_headers {
            (available / row_height) as usize
        } else {
            0
        };
        let tree = slate::STreeView::arrange(&rows, start, slots, |row| row.depth as usize);
        let pinned = tree.pinned.len();
        let clip_top = body_top + pinned as i32 * row_height;
        let capacity = ((available + remainder + row_height - 1) / row_height) as usize;
        let visible = (tree.first..rows.len()).map(Some);
        for (row, index) in tree
            .pinned
            .into_iter()
            .chain(visible)
            .take(if self.collapsed { 0 } else { capacity })
            .enumerate()
        {
            let fixed = row < pinned;
            let top = body_top + row as i32 * row_height - if fixed { 0 } else { remainder };
            ui.draw.set_clip(Rect::new(
                x,
                if fixed { body_top } else { clip_top },
                right,
                bar.track.max.y,
            ));
            let Some(index) = index else {
                let gap = Rect::new(left, top, divider, top + row_height);
                ui.label(gap, "…", font, MUTED);
                continue;
            };
            let entry = &rows[index];
            let mid = top + row_height / 2;
            let bottom = top + row_height;
            let body = Rect::new(x, top, right, bottom);
            let selected = match entry.item {
                Item::Actor(i) => self.is_selected(i),
                Item::Folder(id) => self.folder == Some(id),
            };
            let row_color = Self::row_color(index + 1, selected, body.contains(ui.pointer));
            ui.draw.fill(body, row_color);
            let [arrow, image, bounds] = Self::primary(
                Rect::new(left, top, divider, bottom),
                entry.depth + 1,
                matches!(entry.item, Item::Actor(_)),
            );
            let icon = center(image);
            let row_clip = ui.draw.clip;
            let mut primary_clip = row_clip;
            primary_clip.max.x = primary_clip.max.x.min(divider);
            let (label, kind, visibility) = match entry.item {
                Item::Actor(i) => {
                    let actor = &self.world.actors[i];
                    ui.hit(body, select(i));
                    let kind = self.kind(i);
                    ui.draw.set_clip(primary_clip);
                    Self::class_icon(ui, kind, icon, mid);
                    ui.draw.set_clip(row_clip);
                    (
                        actor.label.as_str(),
                        FText::class_name(kind),
                        self.world.editor_visibility(i).map(|v| (v, toggle(i))),
                    )
                }
                Item::Folder(guid) => {
                    let Some(folder) = self
                        .world
                        .partition
                        .as_ref()
                        .and_then(|p| p.folders.get(&guid))
                    else {
                        continue;
                    };
                    ui.hit(body, (actions.select_folder)(guid));
                    ui.draw.set_clip(primary_clip);
                    ui.captioned_icon(
                        image,
                        slate::Icon::TreeFolder(entry.open),
                        0xffffff,
                        &folder.label,
                    );
                    ui.draw.set_clip(row_clip);
                    let mut actors = self
                        .hierarchy
                        .descendants(entry.item)
                        .into_iter()
                        .filter_map(|i| self.world.editor_visibility(i))
                        .peekable();
                    let visible = actors
                        .peek()
                        .is_some()
                        .then(|| (actors.any(|v| v), branch[1](entry.item)));
                    (
                        folder.label.as_str(),
                        FText::localized(
                            "SceneOutlinerActorInfoColumn",
                            "FolderTypeName",
                            "Folder",
                        ),
                        visible,
                    )
                }
            };
            if package_columns && let Some(p) = external {
                let badge = match entry.item {
                    Item::Actor(i) => p.source.get(i).map(|_| self.dirty_actors.contains_key(&i)),
                    Item::Folder(guid) => p
                        .folders
                        .contains_key(&guid)
                        .then_some(self.dirty_folders.contains_key(&guid)),
                };
                if let Some(dirty) = badge {
                    let slot = Rect::new(gutters[1].min.x, top, gutters[1].max.x, bottom);
                    let badge = slate::Icon::PackageBadge(dirty);
                    let tint = ui.icon_highlight(slot, badge, FG);
                    ui.icon(center(slot), mid, badge, tint);
                }
            }
            if let Some((shown, action)) = visibility {
                ui.hit(Rect::new(x, top, gutters[0].max.x, bottom), action);
                if !compact
                    || selected
                    || !shown
                    || body.contains(ui.pointer)
                    || Rect::new(x, top, gutters[0].max.x, bottom).contains(ui.pointer)
                {
                    Self::eye(ui, Rect::new(x, top, gutters[0].max.x, bottom), shown);
                }
            }
            if entry.branch {
                ui.draw.set_clip(primary_clip);
                slate::SExpanderArrow::paint(
                    ui,
                    arrow,
                    entry.open,
                    selected,
                    branch[0](entry.item),
                    label,
                );
                ui.draw.set_clip(row_clip);
            }
            if let Some((i, edit, action)) = actions.rename
                && entry.item == i
            {
                edit.paint(ui, bounds, label, font, action);
            } else {
                let shortened = match entry.item {
                    Item::Actor(_) => ui.transform.middle_ellipsis(bounds, label, font),
                    Item::Folder(_) => None,
                };
                ui.label(
                    bounds,
                    shortened.as_deref().unwrap_or(label),
                    font,
                    if selected { 0xffffff } else { FG },
                );
            }
            let first = ui.draw.elements.len();
            ui.label(
                Rect::new(body_type + 8, top, right, bottom),
                kind,
                font,
                Style::subdued(if selected { 0xffffff } else { FG }, row_color),
            );
            ui.draw.position_elements(first, [column_origin, 0.]);
        }
        ui.draw.set_clip(r);
        let total = self.hierarchy.actor_count(self.world);
        let ns = "SceneOutliner_ActorBrowsingMode";
        let caption = if self.search.text().is_empty() && !self.drawable_only && !self.selected_only
        {
            if self.selected.is_some() {
                FText::localized(
                    ns,
                    "ShowingAllActorsSelectedFmt",
                    "{0} actors ({1} selected)",
                )
                .replace("{0}", &total.to_string())
                .replace("{1}", &(1 + self.earlier.len()).to_string())
            } else if let Some(partition) = external {
                FText::localized(ns, "ShowingAllLoadedActorsFmt", "{0} actors ({1} loaded)")
                    .replace("{0}", &total.to_string())
                    .replace("{1}", &partition.transforms.len().to_string())
            } else {
                FText::localized(ns, "ShowingAllActorsFmt", "{0} actors")
                    .replace("{0}", &total.to_string())
            }
        } else {
            let shown = rows
                .iter()
                .filter(|row| matches!(row.item, Item::Actor(i) if !self.selected_only || self.is_selected(i)))
                .count();
            if self.selected.is_some() {
                FText::localized(
                    ns,
                    "ShowingOnlySomeActorsSelectedFmt",
                    "Showing {0} of {1} actors ({2} selected)",
                )
                .replace("{2}", &(1 + self.earlier.len()).to_string())
            } else {
                FText::localized(ns, "ShowingOnlySomeActorsFmt", "Showing {0} of {1} actors")
                    .to_owned()
            }
            .replace("{0}", &shown.to_string())
            .replace("{1}", &total.to_string())
        };
        let font = slate_core::font::FSlateFontInfo::NORMAL;
        let height = ui
            .transform
            .line_height(font)
            .map_or(bands[4].height() as f32, |line| line + 2. * 9.);
        let bottom = self.height_remainder;
        let top = bottom + bands[4].height() as f32 - height;
        ui.draw.align_clip_bottom(tree_start, bar.track.max.y, top);
        if bar.range > 0 {
            let first = ui.draw.elements.len();
            ui.draw.fill(bar.track, Style::RECESSED);
            ui.draw.arrange_vertical(first, 0., top);
        }
        if compact {
            let first = ui.draw.elements.len();
            ui.draw.fill(bands[4], HEADER);
            ui.draw.arrange_vertical(first, top, bottom);
        }
        let first = ui.draw.elements.len();
        ui.centered_label(
            FMargin::symmetric(14, 0).inset(bands[4]),
            &caption,
            font,
            if compact { FG } else { MUTED },
        );
        ui.draw.position_elements(first, [0., (top + bottom) * 0.5]);
        bar.paint_extent(ui, scroll, top);
        ui.draw.set_clip(ui.draw.bounds);
    }
}

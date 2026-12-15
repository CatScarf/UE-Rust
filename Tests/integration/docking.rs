use level_editor::{Action, Panel, SLevelEditor};
use ue_core::{FIntPoint as Point, FIntRect as Rect};

const CLIENT: Rect = Rect::new(0, 0, 1920, 1080);

/// Resolve an action with the same hit grid used by the native window.
fn hit(editor: &SLevelEditor, p: Point) -> Result<Action, String> {
    editor
        .paint(CLIENT.width(), CLIENT.height(), p)
        .at(p)
        .ok_or_else(|| format!("No widget at {p:?}"))
}

/// Exercise a physical down, move and release on a dock widget.
fn drag(editor: &mut SLevelEditor, start: Point, end: Point) -> Result<(), String> {
    let action = hit(editor, start).map_err(|e| format!("Drag start failed: {e}"))?;
    assert!(matches!(action, Action::Resize(_) | Action::Tab(_)));
    editor.begin_dock(CLIENT, start, action);
    editor.drag_dock(CLIENT, end);
    editor.end_dock(CLIENT, end);
    Ok(())
}

/// Verify play view isolation and the pause, step, resume and stop commands.
fn play_session() {
    use level_editor::EPlaySessionState as State;
    let mut editor = SLevelEditor::new("Headless".into());
    let old = editor.view(1280, 720);
    let pose = ue_engine::FLevelViewportInfo {
        cam_position: [3., 4., 5.],
        cam_rotation: [0., 90., 0.],
    };
    editor.play_state = State::Playing;
    editor.play_camera = Some(pose);
    let game = editor.view(1280, 720);
    assert_eq!(game.origin, pose.cam_position);
    assert!(!game.grid && game.selected.is_none());
    editor.execute(Action::PossessEjectPlayer);
    assert!(editor.simulating);
    let bounds = Rect::new(0, 0, 1280, 720);
    assert_eq!(editor.view(1280, 720).origin, pose.cam_position);
    editor.navigate(bounds, 20, 0, false);
    assert_ne!(editor.view(1280, 720).forward, game.forward);
    editor.execute(Action::PossessEjectPlayer);
    assert_eq!(editor.view(1280, 720).forward, game.forward);
    assert!(!editor.simulating);
    editor.execute(Action::PausePlaySession);
    assert_eq!(editor.play_state, State::Paused);
    editor.execute(Action::SingleFrameAdvance);
    assert_eq!(editor.play_state, State::Step);
    editor.play_state = State::Paused;
    editor.execute(Action::ResumePlaySession);
    assert_eq!(editor.play_state, State::Playing);
    editor.execute(Action::StopPlaySession);
    assert_eq!(editor.view(1280, 720).origin, old.origin);
}

/// Move a content tab between wells, switch siblings and verify picking after resize.
pub fn run() -> Result<(), String> {
    search_history().map_err(|e| format!("Filter history: {e}"))?;
    popup_fit();
    multiple_selection();
    play_session();
    scroll_tree().map_err(|e| format!("Outliner scroll failed: {e}"))?;
    let mut e = SLevelEditor::new("Headless".into());
    let outliner = Panel::Outliner;
    let well = e
        .panel(1920, 1080, outliner)
        .ok_or("Missing Outliner well")?;
    let body = e
        .panel_content(1920, 1080, outliner)
        .ok_or("Missing Outliner body")?;
    assert!(body.min.y > well.min.y);
    e.execute(Action::HidePanelTabs(outliner, true));
    assert_eq!(e.panel_content(1920, 1080, outliner), Some(well));
    e.execute(Action::HidePanelTabs(outliner, false));
    assert_eq!(e.panel_content(1920, 1080, outliner), Some(body));
    let search = hit(&e, Point { x: 1550, y: 147 }).map_err(|e| format!("Outliner search: {e}"))?;
    assert!(search == Action::OutlinerSearch);
    e.execute(search);
    for ch in "missing".chars() {
        e.character(ch);
    }
    assert!(hit(&e, Point { x: 1550, y: 225 }).is_err());
    assert!(e.search_key(27));
    for ch in "cube box".chars() {
        e.character(ch);
    }
    assert!(
        hit(&e, Point { x: 1550, y: 225 }).map_err(|e| format!("Outliner result: {e}"))?
            == Action::Select(1)
    );
    assert!(e.search_key(13));
    assert_eq!(e.selected, Some(1));
    e.execute(Action::ClearOutliner);
    e.execute(Action::Collapse);
    assert!(hit(&e, Point { x: 1550, y: 225 }).is_err());
    e.execute(Action::Collapse);
    let initial = e.view(1920, 1080).rect;
    assert_eq!(initial, Rect::new(5, 100, 1461, 776));
    drag(&mut e, Point { x: 1463, y: 404 }, Point { x: 1263, y: 404 })
        .map_err(|e| format!("Main split: {e}"))?;
    assert_eq!(e.view(1920, 1080).rect.max.x, 1261);
    let resized = e.view(1920, 1080);
    let cube = resized
        .project(e.world.actors[1].location)
        .ok_or("Cube outside viewport")?;
    assert_eq!(resized.pick(&e.world, cube), Some(1));
    drag(&mut e, Point { x: 65, y: 795 }, Point { x: 1500, y: 609 })
        .map_err(|e| format!("Content dock: {e}"))?;
    let panel = e
        .panel(1920, 1080, Panel::Content)
        .ok_or("Missing docked Content Browser")?;
    let upper = e
        .panel(1920, 1080, Panel::Outliner)
        .ok_or("Missing upper well")?;
    assert_eq!(panel.min.x - resized.rect.max.x, 5);
    assert_eq!(panel.min.y - upper.max.y, 5);
    assert_eq!(upper.max.y, 477);
    assert_eq!(e.view(1920, 1080).rect.max.y, 1046);
    assert!(e.panel(1920, 1080, Panel::Details).is_none());
    assert!(
        hit(&e, Point { x: 1520, y: 600 }).map_err(|e| format!("Moved tile: {e}"))?
            == Action::Spawn(0)
    );
    let first = Point { x: 1290, y: 496 };
    let next = Point { x: 1490, y: 496 };
    assert!(hit(&e, first).map_err(|e| format!("First tab: {e}"))? == Action::Tab(Panel::Details));
    drag(&mut e, next, first).map_err(|e| format!("Reorder: {e}"))?;
    assert!(
        hit(&e, first).map_err(|e| format!("Reordered tab: {e}"))? == Action::Tab(Panel::Content)
    );
    let canvas = e.paint(CLIENT.width(), CLIENT.height(), first);
    let control = canvas
        .anchor(Action::Close(Panel::Content))
        .ok_or("Missing close brush")?;
    // The button includes the spacer's 1.5-unit content inset in its logical hit bounds.
    assert_eq!((control.width(), control.height()), (16, 18));
    let close = hit(
        &e,
        Point {
            x: control.min.x + control.width() / 2,
            y: control.max.y - 1,
        },
    )
    .map_err(|e| format!("Close control: {e}"))?;
    assert!(close == Action::Close(Panel::Content));
    assert!(e.tab_close_target(Some(Action::Tab(Panel::Content))) == Some(close));
    e.tab_context(close, first);
    let menu = e.paint(CLIENT.width(), CLIENT.height(), first);
    let item = menu.anchor(close).ok_or("Missing context close command")?;
    assert!(item.width() > control.width());
    e.execute(close);
    assert_eq!(e.panel(1920, 1080, Panel::Details), Some(panel));
    e.execute(Action::Drawer);
    assert_eq!(e.panel(1920, 1080, Panel::Content), Some(panel));
    drag(&mut e, first, Point { x: 600, y: 1030 }).map_err(|e| format!("Return to bottom: {e}"))?;
    assert_eq!(e.view(1920, 1080).rect, resized.rect);
    e.execute(Action::ResetLayout);
    assert_eq!(e.view(1920, 1080).rect, initial);
    splitters(&mut e).map_err(|e| format!("Divider behavior: {e}"))
}

/// Keep scroll position, partial rows and captured drags aligned with the outliner hit grid.
fn scroll_tree() -> Result<(), String> {
    let tree = |start, slots| {
        slate::STreeView::arrange(&[0, 1, 2, 3, 4, 4, 4, 4, 0], start, slots, |d| *d)
    };
    assert!(tree(0, 5).pinned.is_empty());
    assert_eq!(tree(1, 5).pinned, [Some(0), Some(1), Some(2), Some(3)]);
    assert_eq!(tree(2, 4).pinned, [Some(0), None, Some(3)]);
    assert_eq!(tree(6, 5).first, 7);
    assert_eq!(tree(6, 5).pinned, [Some(3)]);
    assert!(tree(8, 5).pinned.is_empty());
    assert!(tree(2, 1).pinned.is_empty());
    let mut editor = SLevelEditor::new("Tree".into());
    for _ in 0..32 {
        editor.execute(Action::Spawn(0));
    }
    editor.select_actor(Some(0));
    let target = Action::ScrollBar(Panel::Outliner);
    let frame = |e: &SLevelEditor| e.paint(1280, 720, Point { x: 0, y: 0 });
    let initial = frame(&editor);
    let track = initial.anchor(target).ok_or("No tree scrollbar")?;
    let first = initial
        .anchor(Action::Select(0))
        .ok_or("Missing first row")?;
    assert_eq!(track.min.y + first.height(), first.min.y);
    assert_eq!(track.width(), 12);
    assert_eq!(first.max.x, track.min.x);
    let pointer = Point {
        x: first.min.x + 52,
        y: first.min.y + 1,
    };
    assert!(editor.scroll_panel(&initial, pointer, -1.));
    let moved = frame(&editor);
    assert!(moved.anchor(Action::Select(0)).is_none());
    let clipped = moved.anchor(Action::Select(1)).ok_or("Lost partial row")?;
    assert_eq!(clipped.min.y, first.min.y);
    assert_eq!(clipped.height(), first.height() * 2 - 32);
    assert!(moved.at(pointer) == Some(Action::Select(1)));
    assert!(moved.anchor(Action::Collapse).is_some());
    editor.execute(Action::StackHierarchy);
    let flat = frame(&editor);
    assert!(flat.anchor(Action::Collapse).is_none());
    assert_eq!(
        flat.anchor(Action::Select(0))
            .ok_or("Unpinned first row")?
            .min
            .y,
        track.min.y
    );
    editor.execute(Action::StackHierarchy);
    let grab = editor
        .begin_panel_scroll(&moved, Panel::Outliner, track.min)
        .ok_or("Missing track capture")?;
    editor.drag_panel_scroll(&moved, track.max.y + 80, grab);
    let last = editor.world.actors.len() - 1;
    let last_row = frame(&editor)
        .anchor(Action::Select(last))
        .ok_or("Last row not reachable")?;
    assert_eq!(last_row.max.y, track.max.y);
    editor.select_actor(Some(17));
    let revealed = frame(&editor)
        .anchor(Action::Select(17))
        .ok_or("Selection not revealed")?;
    assert_eq!(revealed.height(), first.height());
    editor.execute(Action::Collapse);
    assert!(frame(&editor).anchor(target).is_none());
    editor.execute(Action::OutlinerSearch);
    for ch in "NoSuchActor".chars() {
        editor.character(ch);
    }
    assert!(frame(&editor).anchor(target).is_none());
    editor.execute(Action::ClearOutliner);
    assert_eq!(frame(&editor).anchor(Action::Select(0)), Some(first));
    Ok(())
}

/// Reopen recent searches by their actual popup hit rectangles.
fn search_history() -> Result<(), String> {
    let mut e = SLevelEditor::new("History".into());
    let canvas = |e: &SLevelEditor| e.paint(1920, 1080, Point { x: 0, y: 0 });
    let trigger = canvas(&e)
        .anchor(Action::OutlinerHistory)
        .ok_or("Missing filter arrow")?;
    assert!(canvas(&e).at(trigger.min) == Some(Action::OutlinerHistory));
    e.execute(Action::OutlinerHistory);
    assert!(canvas(&e).anchor(Action::RecallOutliner(0)).is_none());
    e.execute(Action::Dismiss);
    e.world.actors[0].label = "立方体".into();
    for label in [
        "first",
        "second",
        "立方体",
        "fourth",
        "fifth",
        "sixth",
        "立方体",
    ] {
        e.execute(Action::ClearOutliner);
        for ch in label.chars() {
            e.character(ch);
        }
        e.blur();
    }
    assert_eq!(e.selected, Some(1));
    e.execute(Action::ClearOutliner);
    e.execute(Action::OutlinerHistory);
    let ui = canvas(&e);
    let recent = ui
        .anchor(Action::RecallOutliner(0))
        .ok_or("No recent query")?;
    assert!(recent.min.y >= trigger.max.y);
    assert!(ui.anchor(Action::RecallOutliner(4)).is_some());
    assert!(ui.anchor(Action::RecallOutliner(5)).is_none());
    e.execute(ui.at(recent.min).ok_or("Cannot recall query")?);
    let result = canvas(&e);
    assert!(result.anchor(Action::RecallOutliner(0)).is_none());
    assert!(result.anchor(Action::Select(0)).is_some());
    assert!(result.anchor(Action::Select(1)).is_none());
    assert_eq!(e.selected, Some(1));
    Ok(())
}

/// Flip overflowing menus and clamp oversized panels to their work area.
fn popup_fit() {
    use slate::{EMenuPlacement as Placement, SMenuAnchor};
    let area = Rect::new(30, 10, 330, 210);
    let rect = Rect::new(275, 145, 315, 165);
    let below = SMenuAnchor {
        rect,
        placement: Placement::BelowAnchor,
    };
    assert_eq!(below.arrange(area, 120, 80), Rect::new(210, 65, 330, 145));
    let right = SMenuAnchor {
        rect,
        placement: Placement::MenuRight,
    };
    assert_eq!(right.arrange(area, 120, 80), Rect::new(155, 130, 275, 210));
    let history = SMenuAnchor {
        rect,
        placement: Placement::ComboBoxRight,
    };
    assert_eq!(
        history.arrange(area, 100, 30),
        Rect::new(215, 165, 315, 195)
    );
    assert_eq!(below.arrange(area, 400, 600), area);
}

/// Check directional range selection, filtering and viewport selection masks.
fn multiple_selection() {
    let mut e = SLevelEditor::new("Selection".into());
    for _ in 0..6 {
        e.execute(Action::Spawn(0));
    }
    for (index, actor) in e.world.actors.iter_mut().enumerate() {
        actor.label = format!("{} {index}", if index % 2 == 0 { "Even" } else { "Odd" });
    }
    e.select_actor(Some(5));
    e.click_row(3, true, false);
    e.click_row(1, false, true);
    assert_eq!(e.selected, Some(1));
    let view = e.view(1280, 720);
    for i in 0..6 {
        assert_eq!(view.is_selected(i), matches!(i, 1..=3 | 5));
    }
    e.click_viewport(Some(1), true, false);
    assert_eq!(e.selected, Some(2));
    e.click_viewport(Some(5), false, true);
    e.click_viewport(None, true, false);
    assert_eq!(e.selected, Some(2));
    e.select_actor(Some(0));
    e.execute(Action::OutlinerSearch);
    for ch in "Even".chars() {
        e.character(ch);
    }
    e.click_row(4, true, true);
    let view = e.view(1280, 720);
    assert_eq!(view.selected, Some(4));
    assert_eq!(view.additional_selected, [0, 2].into());
    e.execute(Action::Preview);
    assert!(!(0..6).any(|i| e.view(1280, 720).is_selected(i)));
    e.execute(Action::Preview);
    e.click_viewport(None, false, false);
    let view = e.view(1280, 720);
    assert!(view.selected.is_none() && view.additional_selected.is_empty());
}

/// Verify minimum sizes, proportional sizing, Escape and invalid drops.
fn splitters(e: &mut SLevelEditor) -> Result<(), String> {
    let bottom = Point { x: 220, y: 778 };
    let before = e.view(1920, 1080).rect;
    let action = hit(e, bottom).map_err(|e| format!("Bottom handle: {e}"))?;
    e.begin_dock(CLIENT, bottom, action);
    e.drag_dock(CLIENT, Point { x: 220, y: -10 });
    assert_eq!(e.view(1920, 1080).rect.height(), 160);
    e.cancel_dock();
    assert_eq!(e.view(1920, 1080).rect, before);
    drag(e, Point { x: 1760, y: 479 }, Point { x: 1760, y: 574 })
        .map_err(|e| format!("Inspector split: {e}"))?;
    let panel = e
        .panel(1920, 1080, Panel::Outliner)
        .ok_or("Outliner hidden")?;
    assert_eq!(panel.height(), 474);
    assert_eq!(
        e.panel(1920, 606, Panel::Outliner)
            .ok_or("Missing resized Outliner")?
            .height(),
        (474_f32 * (474. - 5.) / (948. - 5.)).round() as i32
    );
    drag(e, Point { x: 1495, y: 114 }, Point { x: 0, y: 0 })
        .map_err(|e| format!("Invalid drop: {e}"))?;
    assert_eq!(e.panel(1920, 1080, Panel::Outliner), Some(panel));
    e.execute(Action::Preview);
    assert!(e.panel(1920, 1080, Panel::Outliner).is_none());
    assert_eq!(e.view(1920, 1080).rect, CLIENT);
    Ok(())
}

use level_editor::{Action, ELevelViewportType as View, SLevelEditor};
use ue_core::FIntPoint as Point;

/// Trigger an editor action through the painted hit grid.
fn click(editor: &mut SLevelEditor, x: i32, y: i32) -> Result<(), String> {
    let point = Point { x, y };
    let action = editor
        .paint(1920, 1080, point)
        .at(point)
        .ok_or_else(|| format!("No command at {point:?}"))?;
    editor.execute(action);
    Ok(())
}

/// Click the arranged camera entry at its measured position.
fn camera_entry(editor: &mut SLevelEditor, action: Action) -> Result<(), String> {
    let row = editor
        .paint(1920, 1080, Point { x: 0, y: 0 })
        .anchor(action)
        .ok_or("Missing camera command in hit grid")?;
    click(
        editor,
        row.min.x + row.width() / 2,
        row.min.y + row.height() / 2,
    )
    .map_err(|e| format!("Click camera entry: {e}"))
}

/// Traverse a nested menu and verify acceptance and dismissal through the painted focus path.
fn menu_keys() -> Result<(), String> {
    use ue_engine::billboard::FSpriteCategory;
    let mut editor = SLevelEditor::new("Menu".into());
    let origin = Point { x: 0, y: 0 };
    editor.execute(Action::Menu(8));
    let root = editor.paint(1920, 1080, origin);
    assert!(editor.scroll_log(root.draw.bounds, origin, 3));
    assert!(editor.menu_key(&root, 38));
    assert!(editor.menu_key(&root, 13));
    let nested = editor.paint(1920, 1080, origin);
    assert!(nested.anchor(Action::AllSprites(false)).is_some());
    for key in [40, 40, 32] {
        assert!(editor.menu_key(&nested, key));
    }
    for category in FSpriteCategory::ALL {
        assert!(!editor.sprite_category_visible(category));
    }
    editor.execute(Action::Menu(8));
    editor.execute(Action::SubMenu(32));
    assert!(editor.menu_key(&nested, 27));
    assert!(!editor.menu_key(&nested, 40));
    assert!(
        editor
            .paint(1920, 1080, origin)
            .anchor(Action::SubMenu(32))
            .is_none()
    );
    Ok(())
}

/// Cross a sibling on the way to a submenu, then leave the pointer on that sibling.
fn hover_sprites() -> Result<(), String> {
    use std::time::{Duration, Instant};
    let mut editor = SLevelEditor::new("Hover".into());
    editor.execute(Action::Menu(8));
    let origin = Point { x: 0, y: 0 };
    let root = editor.paint(1920, 1080, origin);
    let sprites = root
        .anchor(Action::SubMenu(32))
        .ok_or("Missing sprites row")?
        .min;
    let sibling = root
        .anchor(Action::Vignette)
        .ok_or("Missing vignette row")?
        .min;
    let start = Instant::now();
    let time = |ms| start + Duration::from_millis(ms);
    editor.hover_menu(&root, sprites, 0, start);
    let open = editor.paint(1920, 1080, sprites);
    let child = open
        .anchor(Action::AllSprites(true))
        .ok_or("Hover did not open sprites")?
        .min;
    editor.hover_menu(&open, sibling, 1, time(501));
    assert!(editor.tick_menu(time(1000)));
    editor.hover_menu(&open, child, 1, time(1000));
    assert!(!editor.tick_menu(time(1001)));
    let active = editor.paint(1920, 1080, child);
    assert!(active.anchor(Action::AllSprites(true)).is_some());
    for point in [sprites, child] {
        assert!(active.draw.elements.iter().any(|(_, element)| matches!(
            element,
            slate_core::FSlateDrawElement::Box(rect, slate_core::style::FStyleColors::PRIMARY)
                if rect.contains(point)
        )));
    }
    editor.hover_menu(&open, sibling, 1, time(1050));
    assert!(editor.tick_menu(time(1051)));
    editor.leave_pointer();
    assert!(!editor.tick_menu(time(1052)));
    editor.hover_menu(&open, sibling, 0, time(1100));
    editor.hover_menu(&open, sibling, -1, time(1400));
    assert!(editor.tick_menu(time(1599)));
    assert!(!editor.tick_menu(time(1600)));
    assert!(
        editor
            .paint(1920, 1080, sibling)
            .anchor(Action::AllSprites(true))
            .is_none()
    );
    Ok(())
}

/// Preserve camera rotation while fitting a discontiguous selection through the active lens.
fn focus_selection() -> Result<(), String> {
    let mut editor = SLevelEditor::new("Focus".into());
    editor.world.editor_views = vec![
        None,
        None,
        None,
        Some(ue_engine::FLevelViewportInfo {
            cam_position: [30., 20., 10.],
            cam_rotation: [-25., 42., 18.],
        }),
    ];
    editor.execute(Action::ResetView);
    let first = editor.world.spawn_box("Near", [-100., 60., 50.], [100.; 3]);
    editor.world.spawn_box("Ignore", [10000.; 3], [10.; 3]);
    let last = editor.world.spawn_box("Far", [300., 60., 50.], [100.; 3]);
    editor.select_actor(Some(first));
    editor.click_viewport(Some(last), true, false);
    let before = editor.view(1920, 1080);
    editor.execute(Action::FrameSelection);
    let view = editor.view(1920, 1080);
    assert_eq!(before.forward, view.forward);
    assert_eq!(before.up, view.up);
    let center = [100., 60., 50.];
    let aspect = view.rect.width() as f32 / view.rect.height() as f32;
    let radius = (250_f32.powi(2) + 2. * 50_f32.powi(2)).sqrt();
    for (i, coordinate) in center.into_iter().enumerate() {
        assert!((coordinate - view.origin[i] - radius * aspect * view.forward[i]).abs() < 0.001);
    }
    for i in [first, last] {
        let point = view
            .project(editor.world.actors[i].location)
            .ok_or("Actor behind camera")?;
        assert!(view.rect.contains(point));
    }
    editor.select_actor(None);
    editor.execute(Action::FrameSelection);
    assert_eq!(editor.view(1920, 1080).origin, view.origin);
    Ok(())
}

/// Exercise all seven view commands and the matching pixel and world coordinates.
pub fn run() -> Result<(), String> {
    focus_selection().map_err(|e| format!("Focus selection: {e}"))?;
    menu_keys().map_err(|e| format!("Menu navigation: {e}"))?;
    hover_sprites().map_err(|e| format!("Hover sprites: {e}"))?;
    flight().map_err(|e| format!("Camera navigation failed: {e}"))?;
    saved_pose().map_err(|e| format!("Saved viewport failed: {e}"))?;
    for value in 0..=255u8 {
        let pixel = [value, 255 - value, value / 2, value];
        assert_eq!(
            ue_core::color::FLinearColor::from_bgra(pixel).to_bgra(),
            pixel
        );
    }
    let mut editor = SLevelEditor::new("Headless".into());
    use ue_engine::billboard::FSpriteCategory as Category;
    assert_eq!(
        Category::for_component("PlayerStart", true),
        Some(Category::Navigation)
    );
    assert_eq!(
        Category::for_component("PlayerStart", false),
        Some(Category::PlayerStart)
    );
    for action in [
        Action::AllSprites(false),
        Action::SpriteCategory(Category::Lighting),
        Action::AllSprites(true),
    ] {
        for command in [Action::Menu(8), Action::SubMenu(32), action] {
            camera_entry(&mut editor, command)
                .map_err(|e| format!("Open sprite visibility menu: {e}"))?;
        }
        for category in Category::ALL {
            let expected =
                action == Action::AllSprites(true) || action == Action::SpriteCategory(category);
            assert_eq!(editor.sprite_category_visible(category), expected);
        }
    }
    for flag in [
        Action::Fog,
        Action::Vignette,
        Action::BillboardSprites,
        Action::Cameras,
    ] {
        camera_entry(&mut editor, Action::Menu(8)).map_err(|e| format!("Open show flags: {e}"))?;
        camera_entry(&mut editor, flag).map_err(|e| format!("Change show flags: {e}"))?;
    }
    let flags = editor.view(1920, 1080);
    assert!(!flags.fog);
    assert!(!flags.show_cameras);
    assert_eq!(flags.post_process.vignette_intensity, 0.);
    editor.execute(Action::GameView);
    let gameplay = editor.view(1920, 1080);
    assert!(gameplay.fog);
    assert_eq!(gameplay.post_process.vignette_intensity, 0.4);
    editor.execute(Action::GameView);
    assert!(!editor.view(1920, 1080).fog);
    editor.execute(Action::Toggle(0));
    let location = [61., -79., 100.];
    editor.world.actors[1].location = location;
    for (row, (axis, sign)) in [(2, -1.), (2, 1.), (0, -1.), (0, 1.), (1, -1.), (1, 1.)]
        .into_iter()
        .enumerate()
    {
        click(&mut editor, 65, 122).map_err(|e| format!("Camera switcher: {e}"))?;
        camera_entry(&mut editor, Action::Projection(View::VIEWS[row + 1]))
            .map_err(|e| format!("View {row}: {e}"))?;
        let view = editor.view(1920, 1080);
        assert!(view.parallel);
        let frame = editor.paint(1920, 1080, Point { x: 0, y: 0 });
        let width = (100. / view.focal).log10().round();
        let length = (view.focal * 10_f32.powf(width)) as i32;
        assert!(frame.draw.elements.iter().any(|(_,e)|matches!(e,slate_core::FSlateDrawElement::Line(a,b,_) if a.x==view.rect.min.x+130 && b.x-a.x==length && a.y==b.y)));
        assert_eq!(view.forward[axis], sign);
        let at = view.project(location).ok_or("Center not projected")?;
        let mut behind = location;
        behind[axis] += sign * 180.;
        assert_eq!(view.project(behind), Some(at));
        let index = editor.world.spawn_box("Rear", behind, [60.; 3]);
        assert_eq!(view.pick(&editor.world, at), Some(1));
        editor.execute(Action::Toggle(1));
        assert_eq!(view.pick(&editor.world, at), Some(index));
        editor.execute(Action::Toggle(1));
        editor.select_actor(Some(index));
        editor.execute(Action::Remove);
        editor.orbit(&view, 32, -54);
        let moved = editor.view(1920, 1080);
        let after = Point {
            x: at.x + 32,
            y: at.y - 54,
        };
        assert_eq!(moved.project(location), Some(after));
        assert_eq!(moved.pick(&editor.world, after), Some(1));
        assert_eq!(moved.pick(&editor.world, Point { x: 2, y: 10 }), None);
        editor.zoom(&moved, Some(after), 1.);
        let closer = editor.view(1920, 1080);
        assert!((closer.focal / moved.focal - 1.125).abs() < 1e-5);
        let pixel = closer.project(location).ok_or("Zoom lost the actor")?;
        assert!((pixel.x - after.x).abs() <= 1 && (pixel.y - after.y).abs() <= 1);
        editor.zoom(&closer, Some(after), -1.);
        assert_eq!(editor.view(1920, 1080).project(location), Some(after));
    }
    editor.execute(Action::Projection(View::Perspective));
    let before = editor.view(1920, 1080);
    editor.zoom(&before, None, 1.);
    let dolly = editor.view(1920, 1080);
    assert_eq!(dolly.focal, before.focal);
    for i in 0..3 {
        assert!((dolly.origin[i] - before.origin[i] - before.forward[i] * 96.).abs() < 0.001);
    }
    editor.zoom(&dolly, None, -1.);
    editor.select_actor(Some(1));
    editor.click_viewport(Some(0), true, false);
    editor.execute(Action::GameView);
    let game = editor.view(1920, 1080);
    assert_eq!(game.selected, None);
    assert!(game.additional_selected.is_empty());
    assert!(
        editor
            .paint(1920, 1080, ue_core::FIntPoint { x: 0, y: 0 })
            .anchor(Action::ScreenDrag)
            .is_none()
    );
    editor.execute(Action::GameView);
    let restored = editor.view(1920, 1080);
    assert_eq!(restored.selected, Some(0));
    assert_eq!(restored.additional_selected, [1].into());
    editor.select_actor(Some(1));
    editor.execute(Action::MeshEdges);
    camera_entry(&mut editor, Action::Menu(7)).map_err(|e| format!("Open camera options: {e}"))?;
    camera_entry(&mut editor, Action::GameView).map_err(|e| format!("Enable game view: {e}"))?;
    let game = editor.view(1920, 1080);
    assert!(!game.grid && !game.mesh_edges);
    let has_axes = |e: &SLevelEditor| {
        e.paint(1920, 1080, Point { x: 0, y: 0 })
            .draw
            .elements
            .iter()
            .any(|(clip, item)| {
                *clip == game.rect
                    && matches!(item,slate_core::FSlateDrawElement::Font(_,s,_,_) if s=="X")
            })
    };
    assert!(!has_axes(&editor));
    assert_eq!(game.selected, None);
    editor.execute(Action::Grid);
    editor.execute(Action::GameView);
    let editing = editor.view(1920, 1080);
    assert!(editing.grid && editing.mesh_edges);
    assert!(has_axes(&editor));
    assert_eq!(editing.selected, Some(1));
    editor.execute(Action::GameView);
    assert!(editor.view(1920, 1080).grid);
    editor.execute(Action::Projection(View::Top));
    editor.execute(Action::GameView);
    assert_eq!(editor.view(1920, 1080).selected, Some(1));
    editor.execute(Action::MeshEdges);
    let top = editor.view(1920, 1080);
    editor.drag_axis(1920, 1080, 1, 40, 0);
    editor.drag_axis(1920, 1080, 0, 0, -24);
    editor.drag_axis(1920, 1080, 2, 15, 18);
    let shifted = editor.world.actors[1].location;
    assert_eq!(shifted[2], location[2]);
    assert!(((shifted[1] - location[1]) * top.focal - 40.).abs() < 0.001);
    assert!(((shifted[0] - location[0]) * top.focal - 24.).abs() < 0.001);
    editor.execute(Action::FrameSelection);
    let view = editor.view(1920, 1080);
    assert_eq!(
        view.project(shifted).map(|p| p.x),
        Some(view.center[0] as i32)
    );
    click(&mut editor, 65, 122).map_err(|e| format!("Open projection list: {e}"))?;
    camera_entry(&mut editor, Action::Projection(View::Perspective))
        .map_err(|e| format!("Perspective: {e}"))?;
    assert!(!editor.view(1920, 1080).parallel);
    click(&mut editor, 180, 121).map_err(|e| format!("Shading menu: {e}"))?;
    let channels = ue_engine::ESceneTextureId::CHANNELS;
    for (index, channel) in channels.into_iter().enumerate() {
        camera_entry(&mut editor, Action::SubMenu(26)).map_err(|e| format!("Buffer menu: {e}"))?;
        camera_entry(&mut editor, Action::VisualizeBuffer(channel))
            .map_err(|e| format!("Select channel: {e}"))?;
        let channel_view = editor.view(1920, 1080);
        assert_eq!(
            channel_view.mode,
            ue_engine::EViewModeIndex::VisualizeBuffer
        );
        assert_eq!(channel_view.buffer, channel);
        if index + 1 < channels.len() {
            camera_entry(&mut editor, Action::Menu(10))
                .map_err(|e| format!("Reopen shading: {e}"))?;
        }
    }
    assert_eq!(
        editor.view(1920, 1080).mode,
        ue_engine::EViewModeIndex::VisualizeBuffer
    );
    editor.execute(Action::MeshEdges);
    editor.execute(Action::Projection(View::Front));
    assert!(editor.view(1920, 1080).mesh_edges);
    assert_eq!(
        editor.view(1920, 1080).mode,
        ue_engine::EViewModeIndex::VisualizeBuffer
    );
    Ok(())
}

/// Exercise flight, camera-plane panning and cancellation without a real clock.
fn flight() -> Result<(), String> {
    let mut editor = SLevelEditor::new("Flight".into());
    let bounds = ue_core::FIntRect::new(0, 0, 1920, 1080);
    editor.flight_speed(1.);
    assert!((editor.camera_speed() - 1.1).abs() < 0.0001);
    editor.execute(Action::Menu(15));
    let frame = editor.paint(1920, 1080, Point { x: 0, y: 0 });
    let field = frame
        .anchor(Action::SpeedSlider)
        .ok_or("Missing speed entry")?;
    assert!(frame.at(field.min) == Some(Action::SpeedSlider));
    let width = field.width().max(100);
    editor.slide_speed(width, 0);
    assert_eq!(editor.camera_speed(), 1.1);
    editor.slide_speed(width, -width);
    assert_eq!(editor.camera_speed(), 0.33);
    editor.slide_speed(width * 2, width);
    let halfway = 0.33 + (32. - 0.33) * (1. - 0.5_f32.cbrt());
    assert!((editor.camera_speed() - halfway).abs() < 0.00001);
    editor.slide_speed(width, width);
    assert_eq!(editor.camera_speed(), 32.);
    editor.execute(Action::SpeedReset);
    assert_eq!(editor.camera_speed(), 1.);
    editor.execute(Action::Dismiss);
    let initial = editor.view(1920, 1080);
    editor.navigate(bounds, 36, -16, false);
    let turned = editor.view(1920, 1080);
    assert_ne!(initial.forward, turned.forward);
    for i in 0..3 {
        assert!((initial.origin[i] - turned.origin[i]).abs() < 0.001);
    }
    let pose = ue_engine::FLevelViewportInfo {
        cam_position: [0.; 3],
        cam_rotation: [0.; 3],
    };
    editor.world.editor_views = vec![None, None, None, Some(pose)];
    editor.execute(Action::ResetView);
    assert!(editor.flight_key(87, true));
    assert!(editor.flight_key(68, true));
    assert!(editor.flight_key(69, true));
    assert!(editor.fly(bounds, 0.01));
    let moved = editor.view(1920, 1080);
    for v in moved.origin {
        assert!((v - 1.8).abs() < 0.0001);
    }
    assert!(editor.flight_key(87, false));
    assert!(editor.fly(bounds, 0.01));
    let coast = editor.view(1920, 1080);
    assert!(coast.origin[0] < coast.origin[1]);
    editor.stop_flight();
    assert!(!editor.fly(bounds, 0.1));
    editor.navigate(bounds, 20, 10, true);
    let pan = editor.view(1920, 1080);
    assert!(pan.origin[1] < coast.origin[1] && pan.origin[2] > coast.origin[2]);
    editor.execute(Action::Projection(View::Top));
    assert!(!editor.flight_key(87, true));
    Ok(())
}

/// Check serialized camera components, handedness, field of view and movement after restore.
fn saved_pose() -> Result<(), String> {
    use core_uobject::property::FPropertyTag;
    use ue_engine::FLevelViewportInfo;
    let data: Vec<_> = [10_f64, 20., 30.]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect();
    let tag = FPropertyTag {
        name: "CamPosition".into(),
        types: vec!["StructProperty".into(), "Vector".into()],
        flags: 0,
        index: 0,
        data: &data,
    };
    let pose = FLevelViewportInfo::from_fields(&[tag])
        .map_err(|e| format!("Position failed: {e}"))?
        .ok_or("Missing pose")?;
    assert_eq!(pose.cam_position, [10., 20., 30.]);
    let mut editor = SLevelEditor::new("Camera".into());
    editor.world.editor_views = vec![None, None, None, Some(pose)];
    editor.execute(Action::ResetView);
    let view = editor.view(1920, 1080);
    assert_eq!(view.origin, pose.cam_position);
    assert_eq!(view.forward, [1., 0., 0.]);
    assert_eq!(view.right, [0., 1., 0.]);
    assert_eq!(view.up, [0., 0., 1.]);
    assert_eq!(view.focal, view.rect.width() as f32 / 2.);
    camera_entry(&mut editor, Action::Menu(7)).map_err(|e| format!("Open camera lens: {e}"))?;
    camera_entry(&mut editor, Action::FieldOfView)
        .map_err(|e| format!("Focus lens control: {e}"))?;
    editor.adjust_fov(-500);
    let tight = editor.view(1920, 1080);
    assert_eq!(tight.origin, view.origin);
    assert!((tight.focal / view.focal - 1. / 2.5_f32.to_radians().tan()).abs() < 0.0001);
    editor.adjust_fov(500);
    editor.execute(Action::ResetView);
    let wide = editor.view(1920, 1080);
    assert!((wide.focal / view.focal - 1. / 85_f32.to_radians().tan()).abs() < 0.0001);
    let bounds = ue_core::FIntRect::new(0, 0, 1920, 1080);
    for action in [
        Action::Menu(7),
        Action::SubMenu(16),
        Action::SubMenu(22),
        Action::SetBookmark(7, bounds),
    ] {
        camera_entry(&mut editor, action).map_err(|e| format!("Record bookmark: {e}"))?;
    }
    editor.execute(Action::SetBookmark(8, bounds));
    for action in [
        Action::Menu(7),
        Action::SubMenu(16),
        Action::SubMenu(23),
        Action::CompactBookmarks,
    ] {
        camera_entry(&mut editor, action).map_err(|e| format!("Compact slots: {e}"))?;
    }
    assert!(editor.world.bookmarks[..2].iter().all(Option::is_some));
    assert!(editor.world.bookmarks[2..].iter().all(Option::is_none));
    editor.execute(Action::CompactBookmarks);
    editor.execute(Action::ClearAllBookmarks);
    assert!(editor.world.bookmarks.iter().all(Option::is_none));
    editor.execute(Action::Undo);
    assert!(editor.world.bookmarks[..2].iter().all(Option::is_some));
    editor.execute(Action::Undo);
    assert!(editor.world.bookmarks[7..9].iter().all(Option::is_some));
    for action in [
        Action::Menu(7),
        Action::SubMenu(16),
        Action::SubMenu(23),
        Action::SubMenu(24),
        Action::ClearBookmark(8),
    ] {
        camera_entry(&mut editor, action).map_err(|e| format!("Clear slot: {e}"))?;
    }
    assert!(editor.world.bookmarks[8].is_none());
    editor.execute(Action::Undo);
    assert_eq!(editor.unsaved_packages(), 1);
    editor.execute(Action::Undo);
    assert_eq!(editor.unsaved_packages(), 1);
    let edge = view
        .project([110., 120., 30.])
        .ok_or("Expected camera edge")?;
    assert_eq!(edge.x, view.rect.max.x);
    editor.orbit(&view, 360, 0);
    let rotated = editor.view(1920, 1080);
    assert!((rotated.forward[1] - 1.).abs() < 0.0001);
    editor.execute(Action::JumpBookmark(7));
    let restored = editor.view(1920, 1080);
    assert_eq!(view.origin, restored.origin);
    assert_eq!(view.forward, restored.forward);
    editor.execute(Action::ClearBookmark(7));
    assert!(editor.world.bookmarks[7].is_none());
    editor.execute(Action::Undo);
    assert_eq!(
        editor.world.bookmarks[7].map(|b| b.location),
        Some(view.origin)
    );
    editor.execute(Action::Undo);
    assert!(editor.world.bookmarks[7].is_none());
    assert!(!editor.world.modified);
    assert_eq!(editor.unsaved_packages(), 0);
    editor.execute(Action::Redo);
    assert_eq!(editor.unsaved_packages(), 1);
    assert!(editor.world.modified);
    editor.execute(Action::Redo);
    assert!(editor.world.bookmarks[7].is_none());
    let location = FPropertyTag {
        name: "Location".into(),
        types: vec!["StructProperty".into(), "Vector".into()],
        flags: 0,
        index: 0,
        data: &data,
    };
    let mark = ue_engine::UBookMark::from_fields(&[location])
        .map_err(|e| format!("Native bookmark failed: {e}"))?;
    assert_eq!(mark.location, pose.cam_position);
    let mut array = FPropertyTag {
        name: "BookmarkArray".into(),
        types: vec!["ArrayProperty".into(), "ObjectProperty".into()],
        flags: 0,
        index: 0,
        data: &[2, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0],
    };
    let links = ue_engine::UBookMark::links(&array)
        .map_err(|e| format!("Native bookmark slots failed: {e}"))?;
    assert_eq!(&links[..3], &[0, 7, 0]);
    array.data = &array.data[..8];
    assert!(ue_engine::UBookMark::links(&array).is_err());
    editor.execute(Action::FrameSelection);
    assert_ne!(editor.view(1920, 1080).origin, pose.cam_position);
    Ok(())
}

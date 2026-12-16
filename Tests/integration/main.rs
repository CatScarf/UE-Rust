mod audio_ue6_parity;
mod audio_ue6_reference;
mod chaos_ue6_parity;
mod docking;
mod material;
mod niagara_ue6_parity;
mod partition;
mod paths;
mod render_graph;
mod sim_oracle;
mod vector_vm_golden;
mod vector_vm_harness;
mod vector_vm_reference;
mod vector_vm_suites;
mod viewport;
use level_editor::{Action, SLevelEditor};
use ue_core::FIntPoint;

/// Filter live messages and move the same console into a docked well.
fn output_log() -> Result<(), String> {
    use level_editor::{ELogAction as Cmd, ELogMenu as Menu, ELogStyle as Style, Panel};
    let mut e = SLevelEditor::new("Headless".into());
    e.execute(Action::OutputLog);
    for i in 0..40 {
        e.append_log(&format!("LogMesh: Warning: Mesh {i}"));
    }
    e.append_log(&format!("LogMesh: Warning: {}", "Mesh ".repeat(100)));
    e.append_log("Cmd: stat unit");
    assert!(
        e.paint(1920, 1080, FIntPoint::default())
            .anchor(Action::Log(Cmd::Track(true)))
            .is_some()
    );
    let paint = |editor: &SLevelEditor| editor.paint(1920, 1080, FIntPoint::default());
    let click = |editor: &mut SLevelEditor, cmd| {
        let frame = paint(editor);
        let slot = frame
            .anchor(Action::Log(cmd))
            .ok_or_else(|| format!("Missing log control {cmd:?}"))?;
        editor.execute(frame.at(slot.min).ok_or("No log hit")?);
        Ok::<(), String>(())
    };
    let track = Action::Log(Cmd::Track(false));
    assert!(paint(&e).anchor(track).is_some());
    click(&mut e, Cmd::Search).map_err(|e| format!("Search log: {e}"))?;
    for c in "unit".chars() {
        e.character(c);
    }
    assert!(paint(&e).anchor(track).is_none());
    click(&mut e, Cmd::ClearSearch).map_err(|e| format!("Clear query: {e}"))?;
    click(&mut e, Cmd::Menu(Menu::Filters)).map_err(|e| format!("Filter menu: {e}"))?;
    click(&mut e, Cmd::Severity(Style::Warning)).map_err(|e| format!("Hide warnings: {e}"))?;
    assert!(paint(&e).anchor(track).is_none());
    click(&mut e, Cmd::Dock).map_err(|e| format!("Dock log: {e}"))?;
    assert!(e.panel_content(1920, 1080, Panel::OutputLog).is_some());
    assert!(paint(&e).anchor(Action::LogConsole).is_some());
    Ok(())
}

/// Exercise startup choice placement and project form input without touching disk.
fn home_screen() -> Result<(), String> {
    use level_editor::{EHomeAction as Cmd, EHomeSection as Page};
    let mut e = SLevelEditor::new("Headless".into());
    e.execute(Action::Home(Cmd::Navigate(Page::Home)));
    let frame = e.paint(1920, 1080, FIntPoint::default());
    let selector = frame
        .anchor(Action::Home(Cmd::Startup))
        .ok_or("Missing startup selector")?;
    e.execute(frame.at(selector.min).ok_or("Startup selector hit")?);
    let popup = e.paint(1920, 1080, selector.min);
    for choice in [true, false] {
        let item = popup
            .anchor(Action::Home(Cmd::ChooseStartup(choice)))
            .ok_or("Missing startup choice")?;
        assert!(item.max.y <= selector.min.y);
    }
    assert!(e.home.escape());
    let create = frame
        .anchor(Action::Home(Cmd::Navigate(Page::New)))
        .ok_or("Missing new project")?;
    e.execute(frame.at(create.min).ok_or("New project hit")?);
    for ch in "Sample".chars() {
        e.character(ch);
    }
    assert_eq!(e.home.name.text(), "Sample");
    assert!(e.home.escape());
    assert_eq!(e.home.page, Page::Home);
    Ok(())
}

/// Exercise widget hit testing and live world edits without opening a window.
pub fn run() -> Result<(), String> {
    std::thread::scope(|scope| {
        type Fixture = fn() -> Result<(), String>;
        let fixtures: &[(&str, Fixture)] = &[
            ("partition-preview", partition::run),
            ("editor-drawers", run_drawers),
            ("content-browser", browser),
            ("material-preview", material::run),
            ("browser-navigation", paths::run),
            ("viewport", viewport::run),
            ("docking", docking::run),
            ("reference-suites", run_references),
        ];
        let mut workers = Vec::with_capacity(fixtures.len());
        for &(name, run) in fixtures {
            let worker = std::thread::Builder::new()
                .name(name.into())
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, run)
                .map_err(|e| format!("Launch {name}: {e}"))?;
            workers.push((name, worker));
        }
        let editor = run_editor();
        for (name, worker) in workers {
            match worker.join() {
                Ok(result) => result.map_err(|e| format!("Run {name}: {e}"))?,
                Err(payload) => std::panic::resume_unwind(payload),
            }
        }
        editor.map_err(|e| format!("Editor integration: {e}"))
    })
    .map_err(|e| format!("Run integration fixtures: {e}"))
}

/// Keep reference consumers in order while independent editors exercise their own state.
fn run_references() -> Result<(), String> {
    chaos_ue6_parity::run().map_err(|e| format!("Chaos UE6 parity: {e}"))?;
    audio_ue6_parity::run().map_err(|e| format!("Audio UE6 parity: {e}"))?;
    audio_ue6_reference::run().map_err(|e| format!("Audio UE6 reference: {e}"))?;
    vector_vm_golden::run().map_err(|e| format!("VectorVM UE6 golden: {e}"))?;
    niagara_ue6_parity::run().map_err(|e| format!("Niagara UE6 parity: {e}"))?;
    Ok(())
}

/// Paint independent headless drawers without sharing editor input state.
fn run_drawers() -> Result<(), String> {
    output_log().map_err(|e| format!("Output log: {e}"))?;
    console().map_err(|e| format!("Status bar console failed: {e}"))
}

/// Keep viewport input and menu interaction in their original order.
fn run_editor() -> Result<(), String> {
    render_graph::run().map_err(|e| format!("Render graph: {e}"))?;
    crate::sky::view_cache();
    let mut selection = SLevelEditor::new("Headless".into());
    selection.world = ue_engine::UWorld::default();
    for (i, name) in ["First", "Second", "Third"].into_iter().enumerate() {
        selection
            .world
            .spawn_box(name, [i as f32 * 20., 0., 0.], [10.; 3]);
    }
    selection.wireframe_supported = true;
    selection.execute(Action::ViewMode(ue_engine::EViewModeIndex::BrushWireframe));
    assert_eq!(
        selection.view(1920, 1080).mode,
        ue_engine::EViewModeIndex::BrushWireframe
    );
    selection.select_frustum(&[0, 1], false);
    selection.select_frustum(&[1, 2], true);
    let picked = selection.view(1920, 1080);
    assert_eq!(picked.selected, Some(2));
    assert!(picked.is_selected(0) && picked.is_selected(1));
    selection.select_frustum(&[], false);
    assert!(!selection.view(1920, 1080).is_selected(0) && selection.selected.is_none());
    home_screen().map_err(|e| format!("Home navigation: {e}"))?;
    reflection().map_err(|e| format!("Reflection failed: {e}"))?;
    let mut editor = SLevelEditor::new("Headless".into());
    let view = editor.view(1920, 1080);
    editor.execute(Action::Menu(10));
    let menu = editor.paint(1920, 1080, FIntPoint { x: 0, y: 0 });
    let field = menu
        .anchor(Action::ExposureStep(0))
        .ok_or("Missing EV100 input")?;
    assert!(menu.at(field.min) == Some(Action::ExposureStep(0)));
    editor.adjust_exposure(5);
    assert_eq!(
        editor.view(1920, 1080).post_process.auto_exposure_bias,
        -0.5
    );
    editor.execute(Action::ExposureStep(100));
    assert_eq!(
        editor.view(1920, 1080).post_process.auto_exposure_bias,
        -20.
    );
    editor.execute(Action::GameExposure);
    assert_eq!(
        editor.view(1920, 1080).post_process.auto_exposure_bias,
        view.post_process.auto_exposure_bias
    );
    editor.execute(Action::Dismiss);
    let projected = view
        .project(editor.world.actors[1].location)
        .ok_or("Cube behind camera")?;
    assert_eq!(view.pick(&editor.world, projected), Some(1));
    editor.execute(Action::Toggle(1));
    assert_ne!(view.pick(&editor.world, projected), Some(1));
    editor.execute(Action::Toggle(1));
    editor.drag_axis(1920, 1080, 0, 18, 0);
    assert!(editor.world.actors[1].location[0] > 0.);
    let point = FIntPoint { x: 370, y: 900 };
    let canvas = editor.paint(1920, 1080, point);
    let hit = canvas.at(point).ok_or("Missing column tile")?;
    assert!(hit == Action::Spawn(1));
    editor.execute(hit);
    let index = editor.selected.ok_or("New column was not selected")?;
    assert_eq!(editor.world.actors[index].size[2], 220.);
    let start = editor.world.actors[index].location[0];
    editor.execute(Action::Move(0, -10));
    assert_eq!(editor.world.actors[index].location[0], start - 10.);
    editor.execute(Action::Toggle(index));
    assert!(!editor.world.actors[index].visible);
    editor.execute(Action::Duplicate);
    assert_eq!(editor.world.actors.len(), 4);
    editor.execute(Action::Remove);
    assert_eq!(editor.world.actors.len(), 3);
    assert_eq!(editor.selected, None);
    editor.execute(Action::Drawer);
    let closed = editor.paint(1920, 1080, point);
    assert!(!matches!(closed.at(point), Some(Action::Spawn(_))));
    editor.execute(Action::Menu(0));
    let menu = editor.paint(960, 600, point);
    let new_level = menu
        .anchor(Action::New)
        .ok_or("Missing New Level menu command")?;
    assert!(menu.at(new_level.min) == Some(Action::New));
    let search = menu
        .anchor(Action::MenuSearch)
        .ok_or("Missing file menu filter")?;
    editor.execute(menu.at(search.min).ok_or("File menu search hit failed")?);
    for ch in "ctrl+n".chars() {
        editor.character(ch);
    }
    let filtered = editor.paint(960, 600, point);
    assert!(filtered.anchor(Action::New).is_some());
    assert!(filtered.anchor(Action::SubMenu(43)).is_none());
    assert!(editor.menu_key(&filtered, 27));
    assert!(
        editor
            .paint(960, 600, point)
            .anchor(Action::MenuSearch)
            .is_some()
    );
    editor.execute(Action::Preview);
    assert!(editor.preview);
    let full = editor.paint(960, 600, point);
    assert!(full.at(FIntPoint { x: 25, y: 20 }) == Some(Action::Preview));
    Ok(())
}

/// Select a configured startup asset, scroll through the registry and switch to actor editing.
fn browser() -> Result<(), String> {
    let mut editor = SLevelEditor::new("Headless".into());
    let mut registry = asset_registry::FAssetRegistry::default();
    for index in 0..12 {
        registry.assets.push(asset_registry::FAssetData {
            path: format!("Map{index}.umap").into(),
            name: format!("Map{index}"),
            package_name: format!("/Game/Map{index}"),
            class: "World".into(),
            records: Vec::new(),
            thumbnail: None,
            names: 1,
            imports: 2,
            exports: 3,
        });
    }
    editor.set_content("Project".into(), registry, Some("/Game/Map9.Map9"));
    let close = |editor: &level_editor::SLevelEditor| {
        editor
            .paint(1280, 720, Default::default())
            .anchor(level_editor::Action::Exit)
            .ok_or("Missing caption close button")
    };
    let restored = close(&editor)?;
    editor.set_window_maximized(true);
    assert_eq!(close(&editor)?.max.x, 1280);
    assert!(restored.max.x < 1280);
    editor.set_window_maximized(false);
    assert_eq!(close(&editor)?, restored);
    editor.execute(Action::Menu(SLevelEditor::HELP_MENU));
    let help = editor.paint(1920, 1080, Default::default());
    assert!(help.anchor(Action::Shortcuts).is_some());
    assert!(help.anchor(Action::PlayLocation(true)).is_none());
    editor.execute(Action::Dismiss);
    editor.project_badge_menu(FIntPoint { x: 960, y: 10 });
    assert!(
        editor
            .paint(1920, 1080, Default::default())
            .anchor(Action::CopyProjectName)
            .is_some()
    );
    editor.execute(Action::Dismiss);
    assert_eq!(editor.assets()[0].name, "Map9");
    assert_eq!(editor.selected, None);
    let hit = |e: &SLevelEditor, x, y| {
        let p = FIntPoint { x, y };
        e.paint(1920, 1080, p)
            .at(p)
            .ok_or_else(|| format!("No action at {x},{y}"))
    };
    let search_slot = editor
        .paint(1920, 1080, Default::default())
        .anchor(Action::Search)
        .ok_or("Missing asset search")?;
    let search = hit(
        &editor,
        search_slot.min.x + search_slot.width() / 2,
        search_slot.min.y + search_slot.height() / 2,
    )
    .map_err(|e| format!("Search field: {e}"))?;
    assert!(search == Action::Search);
    editor.execute(search);
    for c in "world /GAME/map11🦀".chars() {
        editor.character(c);
    }
    assert!(hit(&editor, 250, 900).is_err());
    assert!(editor.search_key(8));
    assert!(
        hit(&editor, 250, 900).map_err(|e| format!("Filtered index: {e}"))? == Action::Asset(11)
    );
    assert!(editor.search_key(37));
    assert!(editor.search_key(46));
    assert!(hit(&editor, 250, 900).map_err(|e| format!("Delete key: {e}"))? == Action::Asset(2));
    assert!(editor.search_key(27));
    assert!(editor.search_key(27));
    assert!(!editor.search_key(46));
    assert!(hit(&editor, 250, 900).map_err(|e| format!("Reset filter: {e}"))? == Action::Asset(0));
    let window = ue_core::FIntRect::new(0, 0, 1920, 1080);
    let pointer = FIntPoint { x: 250, y: 900 };
    for _ in 0..3 {
        assert!(editor.zoom_content(window, pointer, 1., true));
    }
    let grid = editor.paint(1920, 1080, pointer);
    let panel = level_editor::Panel::Content;
    let track = grid
        .anchor(Action::ScrollBar(panel))
        .ok_or("Missing asset scroll track")?;
    let grab = editor
        .begin_panel_scroll(&grid, panel, track.min)
        .ok_or("Missing asset thumb")?;
    editor.drag_panel_scroll(&grid, track.max.y, grab);
    let end = editor.paint(1920, 1080, pointer);
    let last = end
        .anchor(Action::Asset(11))
        .ok_or("Last package not revealed")?;
    assert!(end.at(last.min) == Some(Action::Asset(11)));
    editor.execute(Action::Asset(11));
    editor.execute(Action::New);
    assert_eq!(editor.assets().len(), 12);
    editor.execute(Action::Browser(level_editor::BrowserAction::Menu(
        level_editor::BrowserMenu::Add,
    )));
    let slot = editor
        .paint(1920, 1080, Default::default())
        .anchor(Action::Shapes(true))
        .ok_or("Missing shapes menu")?;
    let shapes =
        hit(&editor, slot.min.x + 1, slot.min.y + 1).map_err(|e| format!("Shapes: {e}"))?;
    assert!(shapes == Action::Shapes(true));
    editor.execute(shapes);
    assert!(hit(&editor, 250, 900).map_err(|e| format!("Cube: {e}"))? == Action::Spawn(0));
    Ok(())
}

/// Check the tracing transport and exercise history, execution and error recovery through Slate.
fn console() -> Result<(), String> {
    use std::io::Write;
    let (mut writer, lines) = level_editor::FOutputDevice::channel();
    writer
        .write_all(b"INFO Loaded scene\n")
        .map_err(|e| format!("Output delivery failed: {e}"))?;
    let line = lines
        .try_recv()
        .map_err(|e| format!("Output reception failed: {e}"))?;
    assert_eq!(line, "INFO Loaded scene\n");
    let mut e = SLevelEditor::new("Test".into());
    e.append_log(&line);
    let area = ue_core::FIntRect::new(0, 0, 1920, 1080);
    let original = e.view(1920, 1080).rect;
    e.execute(Action::ContentDrawer);
    e.tick_drawer(std::time::Instant::now() + std::time::Duration::from_secs(1));
    let handle = e
        .paint(1920, 1080, area.min)
        .anchor(Action::ResizeDrawer)
        .ok_or("Missing drawer handle")?;
    e.begin_dock(area, handle.min, Action::ResizeDrawer);
    let mut drag = handle.min;
    drag.y -= 40;
    e.end_dock(area, drag);
    let after = e
        .paint(1920, 1080, area.min)
        .anchor(Action::ResizeDrawer)
        .ok_or("Lost resized drawer")?;
    assert_eq!(after.min.y, drag.y);
    assert_eq!(e.view(1920, 1080).rect, original);
    assert!(e.search_key(27));
    assert!(
        e.paint(1920, 1080, area.min)
            .anchor(Action::ResizeDrawer)
            .is_none()
    );
    for width in [540, 1920] {
        let canvas = e.paint(width, 1080, FIntPoint { x: 0, y: 0 });
        let drawer = canvas
            .anchor(Action::ContentDrawer)
            .ok_or("Missing drawer button")?;
        let output = canvas
            .anchor(Action::OutputLog)
            .ok_or("Missing log button")?;
        let input = canvas
            .anchor(Action::Console)
            .ok_or("Missing console input")?;
        assert!(drawer.max.x <= output.min.x && output.max.x <= input.min.x);
        assert!(input.max.x <= width && input.width() > 0);
        for (r, action) in [
            (drawer, Action::ContentDrawer),
            (output, Action::OutputLog),
            (input, Action::Console),
        ] {
            let center = FIntPoint {
                x: r.min.x + r.width() / 2,
                y: r.min.y + r.height() / 2,
            };
            assert!(canvas.at(center) == Some(action));
        }
    }
    e.execute(Action::Console);
    for c in "stat unit".chars() {
        e.character(c);
    }
    assert!(e.search_key(13));
    assert!(e.unit_stats.enabled);
    let ms = std::time::Duration::from_millis;
    e.unit_stats.record(ms(52), ms(1), ms(40));
    e.unit_stats.record(ms(42), ms(1), ms(20));
    {
        let mut actual = e.unit_stats.rows();
        for (title, expected, tint) in [
            ("Frame", 51., 0xe96d63),
            ("Draw", 1., 0x7fca9f),
            ("GPU Time", 38., 0xf4ba70),
        ] {
            let (name, ms, color) = actual.next().ok_or("Missing unit counter")?;
            assert_eq!((name, color), (title, tint));
            assert!((ms - expected).abs() < 1e-9);
        }
        assert!(actual.next().is_none());
    }
    e.execute(Action::StatUnit);
    assert!(e.unit_stats.rows().next().is_none());
    e.execute(Action::Console);
    for c in "ViEwMo".chars() {
        e.character(c);
    }
    let choice = Action::CompleteCommand("viewmode unlit");
    let canvas = e.paint(1920, 1080, FIntPoint::default());
    let row = canvas
        .anchor(choice)
        .ok_or("Missing unlit command suggestion")?;
    assert!(canvas.at(row.min) == Some(choice));
    assert!(
        canvas
            .anchor(Action::CompleteCommand("show grid"))
            .is_none()
    );
    e.execute(choice);
    assert!(e.paint(1920, 1080, row.min).anchor(choice).is_none());
    assert_ne!(e.view(1920, 1080).mode, ue_engine::EViewModeIndex::Unlit);
    assert!(e.search_key(13));
    assert_eq!(e.view(1920, 1080).mode, ue_engine::EViewModeIndex::Unlit);
    for c in "viewmode".chars() {
        e.character(c);
    }
    assert!(e.search_key(9));
    assert!(e.search_key(38));
    assert!(e.search_key(40));
    assert!(e.search_key(27));
    assert!(e.paint(1920, 1080, row.min).anchor(choice).is_none());
    assert!(e.search_key(13));
    assert_eq!(
        e.view(1920, 1080).mode,
        ue_engine::EViewModeIndex::LightingOnly
    );
    for c in "viewmode unlit".chars() {
        e.character(c);
    }
    assert!(e.search_key(13));
    assert_eq!(e.view(1920, 1080).mode, ue_engine::EViewModeIndex::Unlit);
    for cmd in [
        "r.BufferVisualizationTarget Roughness",
        "r.BufferVisualizationTarget Invalid",
    ] {
        for ch in cmd.chars() {
            e.character(ch);
        }
        assert!(e.search_key(13));
        let view = e.view(1920, 1080);
        assert_eq!(view.mode, ue_engine::EViewModeIndex::Unlit);
        assert_eq!(view.buffer, ue_engine::ESceneTextureId::Roughness);
    }
    for ch in "viewmode VisualizeBuffer".chars() {
        e.character(ch);
    }
    assert!(e.search_key(13));
    assert_eq!(
        e.view(1920, 1080).mode,
        ue_engine::EViewModeIndex::VisualizeBuffer
    );
    for c in "show grid".chars() {
        e.character(c);
    }
    assert!(e.search_key(13));
    assert!(!e.view(1920, 1080).grid);
    assert!(e.search_key(38));
    assert!(e.search_key(13));
    assert!(e.view(1920, 1080).grid);
    for c in "nonexistent".chars() {
        e.character(c);
    }
    assert!(e.search_key(13));
    let area = ue_core::FIntRect::new(0, 0, 1920, 1080);
    assert!(e.scroll_log(area, FIntPoint { x: 400, y: 870 }, 1));
    assert!(e.search_key(27));
    assert!(!e.scroll_log(area, FIntPoint { x: 400, y: 870 }, 1));
    Ok(())
}

/// Verify generated descriptors against actual object layout and safe property references.
fn reflection() -> Result<(), String> {
    use core_uobject::{StaticClass, StaticStruct};
    use ue_engine::{AActor, box_elem::FKBoxElem};
    let class = AActor::CLASS;
    let desc = class.structure;
    assert_eq!(desc.name, "AActor");
    assert_eq!(desc.size, size_of::<AActor>());
    assert_eq!(desc.alignment, align_of::<AActor>());
    assert_eq!(desc.properties.len(), 4);
    let field = desc
        .find_property_by_name("Location")
        .ok_or("Missing actor location")?;
    assert_eq!(field.offset, std::mem::offset_of!(AActor, location));
    assert_eq!(field.size, size_of::<[f32; 3]>());
    let mut actor = AActor {
        label: "Actor".into(),
        location: [0.; 3],
        size: [1.; 3],
        visible: true,
    };
    assert!((class.is_instance)(&actor));
    assert!(!(class.is_instance)(&actor.label));
    assert!(field.get::<String>(&actor).is_none());
    assert!(field.get_mut::<[f32; 3]>(&mut actor.label).is_none());
    *field
        .get_mut::<[f32; 3]>(&mut actor)
        .ok_or("Location is not writable")? = [2., 3., 4.];
    assert_eq!(field.get::<[f32; 3]>(&actor), Some(&actor.location));
    assert_eq!(actor.location, [2., 3., 4.]);
    assert!(desc.find_property_by_name("Absent").is_none());
    let shape = FKBoxElem::STRUCT;
    assert_eq!(shape.properties.len(), 3);
    assert_eq!(
        shape.properties[2].offset,
        std::mem::offset_of!(FKBoxElem, dimensions)
    );
    Ok(())
}

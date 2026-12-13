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

/// Exercise all seven view commands and the matching pixel and world coordinates.
pub fn run() -> Result<(), String> {
    let mut editor = SLevelEditor::new("Headless".into());
    editor.execute(Action::Toggle(0));
    let location = [61., -79., 100.];
    editor.world.actors[1].location = location;
    for (row, (axis, sign)) in [(2, -1.), (2, 1.), (0, -1.), (0, 1.), (1, -1.), (1, 1.)]
        .into_iter()
        .enumerate()
    {
        click(&mut editor, 65, 122).map_err(|e| format!("Camera switcher: {e}"))?;
        click(&mut editor, 65, 178 + 27 * row as i32).map_err(|e| format!("View {row}: {e}"))?;
        let view = editor.view(1920, 1080);
        assert!(view.parallel);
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
        editor.orbit(32, -54);
        let moved = editor.view(1920, 1080);
        let after = Point {
            x: at.x + 32,
            y: at.y - 54,
        };
        assert_eq!(moved.project(location), Some(after));
        assert_eq!(moved.pick(&editor.world, after), Some(1));
        assert_eq!(moved.pick(&editor.world, Point { x: 2, y: 10 }), None);
        editor.zoom(1.);
        assert!(editor.view(1920, 1080).focal > moved.focal);
    }
    editor.select_actor(Some(1));
    editor.execute(Action::Projection(View::Top));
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
    click(&mut editor, 65, 152).map_err(|e| format!("Perspective: {e}"))?;
    assert!(!editor.view(1920, 1080).parallel);
    click(&mut editor, 180, 121).map_err(|e| format!("Shading menu: {e}"))?;
    click(&mut editor, 180, 233).map_err(|e| format!("Normal buffer: {e}"))?;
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

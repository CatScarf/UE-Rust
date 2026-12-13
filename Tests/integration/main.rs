use level_editor::{Action, SLevelEditor};
use ue_core::FIntPoint;

/// Exercise widget hit testing and live world edits without opening a window.
fn main() -> Result<(), String> {
    let schema = ubt::header::metadata();
    let fields = schema["properties"]
        .as_array()
        .ok_or("Missing actor fields")?;
    assert_eq!(fields.len(), 4);
    assert_eq!(fields[1]["name"], "location");
    assert_eq!(fields[1]["size"], 12);
    let mut editor = SLevelEditor::new("Headless".into());
    let view = editor.view(1920, 1080);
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
    assert!(menu.at(FIntPoint { x: 61, y: 37 }) == Some(Action::New));
    editor.execute(Action::Preview);
    assert!(editor.preview);
    let full = editor.paint(960, 600, point);
    assert!(full.at(FIntPoint { x: 25, y: 20 }) == Some(Action::Preview));
    Ok(())
}

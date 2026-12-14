use level_editor::{Action, FAssetDragDropOp, SLevelEditor};
use ue_core::FIntPoint;
use ue_engine::mesh::EMeshView;

/// Resolve a drop through the project camera, mounted template material and actual editor hit regions.
pub fn run(project: &std::path::Path) -> Result<(), String> {
    let mut editor = SLevelEditor::new("D3D12".into());
    editor
        .open_project(project, None)
        .map_err(|e| format!("Open editor level: {e}"))?;
    let Some(id) = editor
        .assets()
        .iter()
        .position(|a| a.name == "MI_Colorway" && a.class == "MaterialInstanceConstant")
    else {
        return Err("Missing MI_Colorway".into());
    };
    editor
        .toggle_mesh(EMeshView::Source)
        .map_err(|e| format!("Resolve source meshes: {e}"))?;
    let name = &editor.assets()[id].package_name.clone();
    let canvas = editor.paint(1920, 1080, Default::default());
    let view = editor.view(1920, 1080);
    let r = view.rect;
    let mesh = |e: &SLevelEditor, i: usize, slot: usize| {
        e.world
            .geometry
            .as_ref()?
            .components
            .get(i)?
            .as_ref()?
            .binding(slot)
    };
    for y in (r.min.y..r.max.y).step_by(24) {
        for x in (r.min.x..r.max.x).step_by(24) {
            let point = FIntPoint { x, y };
            if canvas.at(point) != Some(Action::Orbit) {
                continue;
            }
            let Some((actor, slot)) = view.material_hit(&editor.world, point) else {
                continue;
            };
            let initial = mesh(&editor, actor, slot).ok_or("Missing original material")?;
            if initial.interface.as_ref() == Some(name) {
                continue;
            }
            let drag = FAssetDragDropOp::begin(&editor, id, Default::default())
                .ok_or("No material drag source")?;
            drag.finish(&mut editor, &canvas, point, false);
            let assigned = mesh(&editor, actor, slot).ok_or("Lost slot")?;
            if assigned.interface.as_ref() != Some(name) || !matches!(assigned.surface, Some(Ok(_)))
            {
                return Err(format!(
                    "Failed to assign {name} to actor {actor} slot {slot}: {:?}",
                    editor.last_error()
                ));
            }
            editor
                .toggle_mesh(EMeshView::Collision)
                .map_err(|e| format!("Switch to collision: {e}"))?;
            editor
                .toggle_mesh(EMeshView::Source)
                .map_err(|e| format!("Return to source: {e}"))?;
            if mesh(&editor, actor, slot)
                .and_then(|m| m.interface)
                .as_ref()
                != Some(name)
            {
                return Err("Mode switch discarded material edit".into());
            }
            editor.execute(Action::Undo);
            let before = mesh(&editor, actor, slot).ok_or("Undo lost slot")?;
            if before.interface != initial.interface
                || before.overridden != initial.overridden
                || editor.unsaved_packages() != 0
            {
                return Err("Undo did not restore the project material".into());
            }
            eprintln!(
                "Material drop {name} actor={actor} slot={slot} at {x},{y} replayed and undone"
            );
            return Ok(());
        }
    }
    Err(format!("No visible target for {name} in {r:?}"))
}

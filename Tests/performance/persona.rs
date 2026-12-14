use level_editor::{Action, SLevelEditor};
use skeleton_editor::EPersonaAction as Op;

/// Exercise asset activation, tree expansion, selection reveal and pose switching in one editor.
pub fn run(editor: &mut SLevelEditor, width: i32, height: i32) -> Result<(), String> {
    for name in ["SK_Mannequin", "SKM_Manny_Simple", "SKM_Quinn_Simple"] {
        let Some(index) = editor.assets().iter().position(|a| a.name == name) else {
            continue;
        };
        editor
            .activate(index)
            .map_err(|e| format!("Open {name}: {e}"))?;
        let initial = editor
            .skeleton_editor()
            .ok_or("Missing bone inspector")?
            .selection()
            .1
            .to_owned();
        for op in [
            Op::Branch(0),
            Op::Select(1),
            Op::Space,
            Op::Pose(1),
            Op::Orbit(15, 0),
        ] {
            editor.execute(Action::Persona(op))
        }
        let preview = editor
            .skeleton_editor()
            .ok_or("Lost preview after commands")?;
        let (bone, pose, _) = preview.selection();
        if !bone.eq_ignore_ascii_case("pelvis") || pose == initial {
            return Err(format!("Unexpected {name} selection {bone} in {pose}"));
        }
        let start = std::time::Instant::now();
        let ui = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
        if ui.anchor(Action::Persona(Op::Space)).is_none() {
            return Err(format!("Missing {name} transform inspector"));
        }
        eprintln!(
            "Persona {name}: {bone} / {pose} paint={:?}",
            start.elapsed()
        );
    }
    Ok(())
}

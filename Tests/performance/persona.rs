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
    for asset in [
        "MM_Pistol_Jump_Start",
        "MM_Pistol_Jump_Fall_Loop",
        "MF_Pistol_Idle_ADS",
    ] {
        let Some(index) = editor.assets().iter().position(|a| a.name == asset) else {
            continue;
        };
        editor
            .activate(index)
            .map_err(|e| format!("Open animation {asset}: {e}"))?;
        editor.execute(Action::Persona(Op::Select(1)));
        let start = std::time::Instant::now();
        let first = editor
            .skeleton_editor()
            .ok_or("Missing initial pose")?
            .selection()
            .2;
        editor.execute(Action::Persona(Op::Play));
        let mut changed = false;
        for i in 0..60 {
            let now = start + std::time::Duration::from_secs_f64(f64::from(i) / 60.);
            if !editor
                .tick_animation(now, true)
                .map_err(|e| format!("Play {asset}: {e}"))?
            {
                return Err(format!("{asset} stopped at {i}"));
            }
            changed |= first
                != editor
                    .skeleton_editor()
                    .ok_or("Missing animated pose")?
                    .selection()
                    .2;
        }
        if !changed {
            return Err(format!("Static pelvis in {asset}"));
        }
        let average = start.elapsed() / 60;
        editor.execute(Action::Persona(Op::Scrub(100)));
        if editor
            .tick_animation(start, true)
            .map_err(|e| format!("Seek {asset}: {e}"))?
        {
            return Err("Scrub did not pause".into());
        }
        let (_, frame, _) = editor
            .skeleton_editor()
            .ok_or("Missing end pose")?
            .selection();
        eprintln!("Sequence {asset} end={frame} frame={average:?}");
    }
    Ok(())
}

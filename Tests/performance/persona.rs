use level_editor::{Action, SLevelEditor};
use skeleton_editor::EPersonaAction as Op;

/// Exercise asset activation, tree expansion, selection reveal and pose switching in one editor.
pub fn run(
    editor: &mut SLevelEditor,
    width: i32,
    height: i32,
    renderer: &mut renderer::FSceneRenderer,
    slate: &mut slate_rhi_renderer::FSlateRHIRenderer,
) -> Result<(), String> {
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
        if name.starts_with("SKM_") && editor.wireframe_supported {
            let request = editor
                .mesh_preview(&ui)
                .map_err(|e| format!("Stage {name}: {e}"))?
                .ok_or("Missing hardware mesh")?;
            let [x, y, u, v] = request.rect;
            let total = request.indices.len() / 3;
            slate
                .stage_mesh(&ui.draw, renderer.backend.as_mut(), Some(request))
                .map_err(|e| format!("Mesh stage: {e}"))?;
            let data = slate
                .draw_window(ui.draw)
                .map_err(|e| format!("Mesh background: {e}"))?;
            let views = editor.views(width, height);
            let pixels = renderer
                .render_timed(
                    &views,
                    &editor.world,
                    (width as u32, height as u32),
                    data,
                    true,
                    &mut renderer::FRenderTimings::default(),
                )
                .map_err(|e| format!("Mesh pass: {e}"))?
                .ok_or("Missing mesh output")?;
            let mut covered = 0;
            for row in y..v {
                for column in x..u {
                    let i = ((row * width + column) * 4) as usize;
                    if pixels[i..i + 3] != data[i..i + 3] {
                        covered += 1
                    }
                }
            }
            if covered == 0 {
                return Err(format!("No rasterized triangles in {name}"));
            }
            eprintln!("Persona surface {name} triangles={total} pixels={covered}");
            editor.execute(Action::Persona(Op::ToggleMesh));
            let bones = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
            if editor
                .mesh_preview(&bones)
                .map_err(|e| format!("Return to hierarchy: {e}"))?
                .is_some()
            {
                return Err("Retained mesh over hierarchy".into());
            }
            slate
                .stage_mesh(&bones.draw, renderer.backend.as_mut(), None)
                .map_err(|e| format!("Clear surface: {e}"))?;
        }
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

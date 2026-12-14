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
        if editor.wireframe_supported {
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
    if let Some(index) = editor.assets().iter().position(|a| a.name == "ABP_Unarmed") {
        editor
            .activate(index)
            .map_err(|e| format!("Animation blueprint inspector: {e}"))?;
        let mut first = None;
        let mut changed = false;
        for step in 0..=6 {
            let ui = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
            let action = Action::Persona(Op::State(1));
            if ui.anchor(action).is_none() {
                return Err("Missing state switch".into());
            }
            if editor.wireframe_supported {
                let mesh = editor
                    .mesh_preview(&ui)
                    .map_err(|e| format!("State {step} mesh: {e}"))?
                    .ok_or("No blueprint mesh")?;
                let positions = mesh.vertices.iter().map(|v| v.position).collect::<Vec<_>>();
                if let Some(initial) = &first {
                    changed |= *initial != positions;
                    if step == 6 && (*initial != positions || !changed) {
                        return Err("State preview cycle failed".into());
                    }
                } else {
                    first = Some(positions)
                }
            }
            if step < 6 {
                editor.execute(action);
                editor
                    .tick_animation(std::time::Instant::now(), true)
                    .map_err(|e| format!("Sample state {step}: {e}"))?;
            }
        }
        eprintln!("Persona ABP_Unarmed inspected six state sources");
    }
    for name in ["BS_Idle_Walk_Run", "AO_Pistol", "AO_Rifle"] {
        let Some(index) = editor.assets().iter().position(|a| a.name == name) else {
            continue;
        };
        editor
            .activate(index)
            .map_err(|e| format!("Open {name}: {e}"))?;
        let canvas = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
        let grid = canvas
            .anchor(Action::Persona(Op::BlendInput))
            .ok_or("Missing blend grid")?;
        let target = slate_core::Point {
            x: grid.min.x + grid.width() / 3,
            y: grid.min.y + grid.height() / 3,
        };
        editor.drag_persona(&canvas, Op::BlendInput, grid.min, target);
        editor
            .tick_animation(std::time::Instant::now(), true)
            .map_err(|e| format!("Preview {name}: {e}"))?;
        let blend = editor
            .skeleton_editor()
            .and_then(|v| v.blend_space())
            .ok_or("Lost preview blend")?;
        if blend.space.is_aim_offset {
            let axis = blend.space.line.as_ref().ok_or("Missing offset axis")?.axis;
            if axis != 1 || blend.last_frame() <= 1 {
                return Err(format!("Unexpected {name} axis or duration"));
            }
            let mut positions = Vec::new();
            for y in [grid.min.y, grid.max.y - 1, grid.min.y] {
                let p = slate_core::Point { x: target.x, y };
                editor.drag_persona(&canvas, Op::BlendInput, grid.min, p);
                editor
                    .tick_animation(std::time::Instant::now(), true)
                    .map_err(|e| format!("Aim endpoint: {e}"))?;
                if editor.wireframe_supported {
                    let request = editor
                        .mesh_preview(&canvas)
                        .map_err(|e| format!("Aim geometry: {e}"))?
                        .ok_or("Missing aim mesh")?;
                    positions.push(
                        request
                            .vertices
                            .iter()
                            .map(|v| v.position)
                            .collect::<Vec<_>>(),
                    );
                }
            }
            if let [a, b, c] = positions.as_slice()
                && (a == b || a != c || a.iter().chain(b).flatten().any(|n| !n.is_finite()))
            {
                return Err(format!("Invalid aim deformation in {name}"));
            }
            eprintln!("Persona {name} sampled both endpoints and returned to the initial pose");
        } else if blend.weights().len() < 2 {
            return Err("Grid drag did not blend clips".into());
        }
        if editor.wireframe_supported {
            playback(editor, (width, height), renderer, slate)
                .map_err(|e| format!("Animation pass {name}: {e}"))?;
        }
    }
    if let Some(index) = editor
        .assets()
        .iter()
        .position(|a| a.name == "MF_Unarmed_Walk_Fwd")
    {
        editor
            .activate(index)
            .map_err(|e| format!("Walk markers: {e}"))?;
        let ui = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
        let mut previous = String::new();
        for i in 0..4 {
            let action = Action::Persona(Op::Marker(i));
            let r = ui.anchor(action).ok_or("Missing marker button")?;
            let pointer = slate_core::Point {
                x: r.min.x + r.width() / 2,
                y: r.min.y + r.height() / 2,
            };
            if ui.at(pointer) != Some(action) {
                return Err(format!("Unreachable marker {i}"));
            }
            editor.execute(action);
            if editor
                .tick_animation(std::time::Instant::now(), true)
                .map_err(|e| format!("Marker {i}: {e}"))?
            {
                return Err("Marker seek left playback running".into());
            }
            let frame = editor
                .skeleton_editor()
                .ok_or("Missing marker pose")?
                .selection()
                .1;
            if frame == previous {
                return Err("Marker did not move the clock".into());
            }
            previous = frame.to_owned();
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
        if editor.wireframe_supported && asset == "MM_Pistol_Jump_Fall_Loop" {
            playback(editor, (width, height), renderer, slate)
                .map_err(|e| format!("Animated preview {asset}: {e}"))?;
        }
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
        transport(editor, width, height, start).map_err(|e| format!("Transport {asset}: {e}"))?;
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

/// Verify the immediate icon legend and both non-looping playback boundaries.
fn transport(
    editor: &mut SLevelEditor,
    width: i32,
    height: i32,
    now: std::time::Instant,
) -> Result<(), String> {
    let canvas = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
    let reverse = Action::Persona(Op::Reverse);
    let slot = canvas.anchor(reverse).ok_or("Missing reverse button")?;
    let pointer = slate_core::Point {
        x: slot.min.x + slot.width() / 2,
        y: slot.min.y + slot.height() / 2,
    };
    editor.show_tooltips = true;
    let hovered = editor.paint(width, height, pointer);
    let tip = hovered.icon_tip().ok_or("No first-frame transport tip")?;
    let copies=hovered.draw.elements.iter().filter(|(_,item)|matches!(item,slate_core::FSlateDrawElement::Brush(_,brush,_) if brush.path.ends_with("PlayControlsPlayReverse.svg"))).count();
    if tip.owner != Some(reverse) || copies < 2 {
        return Err(format!("Reverse legend missing, copies={copies}"));
    }
    editor.execute(Action::Persona(Op::Scrub(100)));
    editor.execute(Action::Persona(Op::Loop));
    editor.execute(reverse);
    let tick = |editor: &mut SLevelEditor, time| {
        editor
            .tick_animation(time, true)
            .map_err(|e| format!("Transport clock: {e}"))
    };
    if !tick(editor, now)? || tick(editor, now + std::time::Duration::from_secs(60))? {
        return Err("Reverse did not stop at the start".into());
    }
    if !editor
        .skeleton_editor()
        .ok_or("Missing reverse preview")?
        .selection()
        .1
        .starts_with("0.0 /")
    {
        return Err("Wrong first frame".into());
    }
    editor.execute(Action::Persona(Op::Play));
    if !tick(editor, now)? || tick(editor, now + std::time::Duration::from_secs(60))? {
        return Err("Forward did not stop at the end".into());
    }
    let frame = editor
        .skeleton_editor()
        .ok_or("Missing forward preview")?
        .selection()
        .1;
    let (current, last) = frame.split_once(" / ").ok_or("Missing transport label")?;
    if current != format!("{last}.0") {
        return Err(format!("Stopped at {frame}"));
    }
    editor.execute(Action::Persona(Op::Loop));
    Ok(())
}

/// Compare rendered animation frames and verify that topology survives playback and seeking.
fn playback(
    editor: &mut SLevelEditor,
    (width, height): (i32, i32),
    renderer: &mut renderer::FSceneRenderer,
    slate: &mut slate_rhi_renderer::FSlateRHIRenderer,
) -> Result<(), String> {
    use std::sync::Arc;
    let mut first = None;
    let mut topology = None;
    let now = std::time::Instant::now();
    let mut elapsed = std::time::Duration::ZERO;
    for percent in [0, 50, 0] {
        let canvas = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
        let track = canvas
            .anchor(Action::Persona(Op::Timeline))
            .ok_or("Missing scrub region")?;
        let point = slate_core::Point {
            x: if percent == 0 {
                track.min.x - 1
            } else {
                track.min.x + track.width() / 2
            },
            y: track.min.y,
        };
        editor.drag_persona(&canvas, Op::Timeline, track.min, point);
        editor
            .tick_animation(now, true)
            .map_err(|e| format!("Seek {percent}: {e}"))?;
        let ui = editor.paint(width, height, slate_core::Point { x: 0, y: 0 });
        let start = std::time::Instant::now();
        let request = editor
            .mesh_preview(&ui)
            .map_err(|e| format!("Sample mesh: {e}"))?
            .ok_or("No animation mesh")?;
        if let Some(indices) = &topology {
            if !Arc::ptr_eq(indices, &request.indices) {
                return Err("Topology changed during playback".into());
            }
        } else {
            topology = Some(request.indices.clone())
        }
        let stable = editor
            .mesh_preview(&ui)
            .map_err(|e| format!("Repaint pose: {e}"))?
            .ok_or("No retained pose")?;
        let view = canvas
            .anchor(Action::Persona(Op::Surface))
            .ok_or("No orbit target")?;
        let center = slate_core::Point {
            x: view.min.x + view.width() / 2,
            y: view.min.y + view.height() / 2,
        };
        if !editor.wheel_persona(&canvas, center, 1.) || !editor.wheel_persona(&canvas, center, -1.)
        {
            return Err("Viewport wheel not handled".into());
        }
        if !Arc::ptr_eq(&stable.vertices, &request.vertices) {
            return Err("Stationary pose regenerated".into());
        }
        let [x, y, u, v] = request.rect;
        slate
            .stage_mesh(&ui.draw, renderer.backend.as_mut(), Some(request))
            .map_err(|e| format!("Stage animation: {e}"))?;
        elapsed += start.elapsed();
        let data = slate
            .draw_window(ui.draw)
            .map_err(|e| format!("Animation background: {e}"))?;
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
            .map_err(|e| format!("Animation pass: {e}"))?
            .ok_or("Missing animation output")?;
        let mut image = Vec::new();
        for row in y..v {
            for column in x..u {
                let i = ((row * width + column) * 4) as usize;
                if pixels[i..i + 3] != data[i..i + 3] {
                    image.push((i, pixels[i], pixels[i + 1], pixels[i + 2]))
                }
            }
        }
        if image.is_empty() {
            let mut bounds = [[f32::MAX, f32::MIN]; 3];
            for vertex in stable.vertices.iter() {
                for (axis, bound) in bounds.iter_mut().enumerate() {
                    let coord = stable.transform[3][axis]
                        + (0..3)
                            .map(|i| vertex.position[i] * stable.transform[i][axis])
                            .sum::<f32>();
                    bound[0] = bound[0].min(coord);
                    bound[1] = bound[1].max(coord);
                }
            }
            return Err(format!(
                "Empty animation frame at {percent}%, clip bounds {bounds:?}, rect {:?}",
                stable.rect
            ));
        }
        if let Some(reference) = &first {
            if (image == *reference) != (percent == 0) {
                return Err(format!("Unexpected rendered pose at {percent}%"));
            }
        } else {
            first = Some(image)
        }
    }
    eprintln!("Persona animated pose and upload {:?}", elapsed / 3);
    Ok(())
}

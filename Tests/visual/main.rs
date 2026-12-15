mod audio;
mod content_examples;
mod first_person;
mod gbuffer;
mod hit_proxy;
mod level;
mod navigation;
mod reference;
mod skinned_preview;
mod texture;
mod texture_preview;
mod wireframe;
use ubt::visual;

/// Compare partial repaints with full execution after moving and removing overlapping elements.
fn retained_window() -> Result<(), String> {
    use slate_core::{FSlateWindowElementList, Rect};
    let mut retained = slate_rhi_renderer::FSlateRHIRenderer::default();
    let mut full = slate_rhi_renderer::FSlateRHIRenderer::default();
    for (width, x) in [
        (96, Some(5)),
        (96, Some(5)),
        (96, Some(28)),
        (96, None),
        (64, Some(3)),
    ] {
        let mut list = FSlateWindowElementList::new(width, 48);
        list.fill(list.bounds, 0x293344);
        if let Some(x) = x {
            list.rounded(Rect::new(x, 5, x + 40, 29), 0x112233, 6);
        }
        if let Some(left) = x {
            list.line(width - 9, 40, width - 1, 45, left as u32);
            list.triangle(
                [
                    slate_core::Point {
                        x: width - 12,
                        y: 36,
                    },
                    slate_core::Point {
                        x: width - 4,
                        y: 30,
                    },
                    slate_core::Point {
                        x: width - 1,
                        y: 38,
                    },
                ],
                left as u32,
            );
        }
        list.set_clip(Rect::new(12, 8, 50, 36));
        list.rounded(Rect::new(8, 10, 52, 33), 0xabcdef, 5);
        let expected = full
            .draw(&list)
            .map_err(|e| format!("Draw complete surface: {e}"))?;
        let actual = retained
            .draw_window(list)
            .map_err(|e| format!("Draw retained surface: {e}"))?;
        if actual != expected {
            return Err(format!(
                "Stale Slate pixels at width {width}, position {x:?}"
            ));
        }
        if x == Some(28) && retained.repainted_pixels() >= 64 * 30 {
            return Err("Distant primitives invalidated the intervening Slate surface".into());
        }
    }
    Ok(())
}

/// Check exact per-pixel counting at both frame boundaries.
fn main() -> Result<(), String> {
    if let Some(path) = std::env::args_os().nth(1) {
        let project = std::path::Path::new(&path);
        if project.file_name().is_some_and(|name| {
            matches!(
                name.to_str(),
                Some(
                    "ExampleProjectWelcome.umap"
                        | "Blueprint_Input_Examples.umap"
                        | "Blueprint_EnhancedInput.umap"
                        | "Blueprint_ProceduralMesh.umap"
                        | "Blueprint_Mouse_Interaction.umap"
                        | "Blueprint_Advanced.umap"
                        | "Blueprint_Overview.umap"
                        | "Blueprint_Splines.umap"
                        | "Blueprint_Communication.umap"
                )
            )
        }) {
            return content_examples::focused(project).map_err(|e| format!("Example map: {e}"));
        }
        if content_examples::matches_project(project)
            .map_err(|e| format!("Identify example project: {e}"))?
        {
            return content_examples::run(project).map_err(|e| format!("Content Examples: {e}"));
        }
        audio::run().map_err(|e| format!("Sound preview: {e}"))?;
        return first_person::run(std::path::Path::new(&path))
            .map_err(|e| format!("Project visual: {e}"));
    }
    if let Some(path) = std::env::var_os("UE_REFERENCE_CAPTURE") {
        reference::capture(std::path::Path::new(&path))
            .map_err(|e| format!("Editor reference capture failed: {e}"))?;
    }
    if render_core::global::FGlobalShader::external_root().is_some() {
        external_clear().map_err(|e| format!("Upstream visibility clear: {e}"))?;
    }
    scale_preference().map_err(|e| format!("Project scale preference: {e}"))?;
    retained_window().map_err(|e| format!("Retained window: {e}"))?;
    slate_resources().map_err(|e| format!("Slate resources: {e}"))?;
    tooltip().map_err(|e| format!("Tooltip composition: {e}"))?;
    cjk().map_err(|e| format!("CJK glyphs failed: {e}"))?;
    dpi().map_err(|e| format!("DPI validation failed: {e}"))?;
    let a = vec![0; (visual::WIDTH * visual::HEIGHT * 3) as usize];
    let mut b = a.clone();
    let last = b.len() - 1;
    b[0] = 1;
    b[1] = 5;
    b[last] = 255;
    let (count, diff) =
        visual::difference(&a, &b).map_err(|e| format!("Pixel comparison failed: {e}"))?;
    assert_eq!(count, 2);
    let last_pixel = visual::region_error(&diff, [1919, 1079, 1920, 1080])
        .map_err(|e| format!("Measure last pixel: {e}"))?;
    assert_eq!(last_pixel.location, [1919, 1079]);
    assert_eq!(last_pixel.above_eight, 1);
    assert_eq!(last_pixel.mae, 85.);
    assert_eq!(b, diff);
    let (mae, rmse) =
        visual::channel_errors(&diff).map_err(|e| format!("RGB statistics failed: {e}"))?;
    assert_eq!(mae, 261. / diff.len() as f64);
    assert_eq!(rmse, (65051. / diff.len() as f64).sqrt());
    assert!(visual::channel_errors(&[]).is_err());
    assert!(visual::channel_errors(&[255]).is_err());
    rounded().map_err(|e| format!("Rounded brush: {e}"))?;
    docking().map_err(|e| format!("Docking regression: {e}"))?;
    gradient().map_err(|e| format!("Gradient regression: {e}"))?;
    thumbnail().map_err(|e| format!("Thumbnail regression: {e}"))
}

/// Check first-frame icon help, edge flipping and input transparency at high DPI.
fn tooltip() -> Result<(), String> {
    use slate_core::{FSlateLayoutTransform, Point, Rect};
    let mut ui = slate::SCanvas::new(260, 120, Point { x: 247, y: 105 });
    ui.transform = FSlateLayoutTransform::new(144).map_err(|e| format!("Scale tooltip: {e}"))?;
    ui.hit(ui.draw.bounds, 0u8);
    ui.tool(
        Rect::new(230, 90, 260, 120),
        slate::Icon::Move,
        "",
        1,
        false,
        false,
    );
    let tip = ui.icon_tip().ok_or("Missing first-frame icon")?;
    let start = ui.draw.elements.len();
    let panel = tip.paint(&mut ui, "Translate Mode", "Select and translate objects");
    assert!(panel.max.x <= 260 && panel.max.y < 90);
    assert_eq!(ui.at(panel.min), Some(0));
    assert_eq!(ui.at(ui.pointer), Some(1));
    assert!(
        ui.draw.elements[start..]
            .iter()
            .any(|(_, e)| matches!(e, slate_core::FSlateDrawElement::Brush(..)))
    );
    let draw = ui.transform.physical(&mut ui.draw, 390, 180);
    slate_rhi_renderer::FSlateRHIRenderer::default()
        .draw(&draw)
        .map_err(|e| format!("Render icon legend: {e}"))?;
    ui.hit(ui.draw.bounds, 2);
    assert!(ui.icon_tip().is_none());
    let mut row = slate::SCanvas::new(260, 120, Point { x: 10, y: 12 });
    row.tool(
        Rect::new(0, 0, 180, 26),
        slate::Icon::Folder,
        "Content",
        1u8,
        false,
        false,
    );
    let icon = row.icon_tip().ok_or("Missing labeled tool legend")?;
    assert!(icon.anchor.width() < 180);
    assert!(row.draw.elements.iter().any(|(_,e)| matches!(e,slate_core::FSlateDrawElement::RoundedBox(r,_,radius,..) if r.width()==icon.anchor.width() && *radius>0.)));
    assert_eq!(row.at(Point { x: 125, y: 12 }), Some(1));
    Ok(())
}

/// Verify external faces and every registered Starship image at desktop scale.
fn slate_resources() -> Result<(), String> {
    use slate_core::font::{FCompositeFont, FSlateFontInfo, FSlateFontRenderer};
    FCompositeFont::initialize().map_err(|e| format!("Load typefaces: {e}"))?;
    let regular = FSlateFontInfo::NORMAL;
    assert_eq!(regular.pixels(), 13);
    assert_eq!(
        FSlateFontInfo {
            dpi: 144,
            ..regular
        }
        .pixels(),
        20
    );
    let measure = |s| FSlateFontRenderer::measure(s, regular).map(|m| m.0);
    assert!(measure("WW") > measure("ii"));
    for dpi in [96, 144, 192] {
        let transform =
            slate_core::FSlateLayoutTransform::new(dpi).map_err(|e| format!("Label DPI: {e}"))?;
        let label = "SM_编辑器静态网格_Cylinder147";
        let rect = slate_core::Rect::new(3, 0, 95, 20);
        let short = transform
            .middle_ellipsis(rect, label, regular)
            .ok_or("Expected clipped actor label")?;
        assert!(
            short.starts_with("SM_") && short.contains('…') && short.ends_with("147"),
            "{short}"
        );
        assert!(transform.middle_ellipsis(rect, &short, regular).is_none());
        assert!(transform.middle_ellipsis(rect, "短名", regular).is_none());
    }
    let mono = |s| FSlateFontRenderer::measure(s, FSlateFontInfo::LOG).map(|m| m.0);
    assert_eq!(mono("iiii"), mono("WWWW"));
    check_console_caret();
    check_field_drag().map_err(|e| format!("Captured text selection: {e}"))?;
    check_text_clicks().map_err(|e| format!("Text field clicks: {e}"))?;
    check_window_frame().map_err(|e| format!("Window frame: {e}"))?;
    check_text_coverage().map_err(|e| format!("SDR font coverage: {e}"))?;
    if std::env::var_os("UE_ENGINE_DIR").is_some_and(|v| !v.is_empty()) {
        use slate_core::app_style::FAppStyle;
        FAppStyle::mount_asset_icons().map_err(|e| format!("Mount test asset icons: {e}"))?;
        let key = FAppStyle::thumbnail_key("/Script/Engine.World");
        assert_eq!(key, "ClassThumbnail.World");
        let world = FAppStyle::brush(key).ok_or("Missing World thumbnail")?;
        assert!(world.path.ends_with("World_64.svg"));
        assert!(
            world
                .rasterize(64, 64, 0xffffff)
                .map_err(|e| format!("World thumbnail: {e}"))?
                .iter()
                .any(|pixel| pixel[3] > 0)
        );
        for &(key, _, size) in FAppStyle::STARSHIP.brushes {
            let brush = FAppStyle::brush(key).ok_or_else(|| format!("Missing {key}"))?;
            let px = (size * 3 / 2) as u32;
            let pixels = brush
                .rasterize(px, px, 0xffffff)
                .map_err(|e| format!("Brush {key}: {e}"))?;
            assert!(pixels.iter().any(|p| p[3] != 0), "Empty brush {key}");
            if key == "ErrorReporting.Box" {
                let wide = brush
                    .rasterize(160, 18, 0xffffff)
                    .map_err(|e| format!("Stretch error brush: {e}"))?;
                for row in 0..3 {
                    assert_eq!(&pixels[row * px as usize..][..3], &wide[row * 160..][..3]);
                }
                assert!(wide[0][3] < wide[80][3]);
                let narrow = brush
                    .rasterize(2, 1, 0xffffff)
                    .map_err(|e| format!("Collapse error brush: {e}"))?;
                assert_eq!(narrow.len(), 2);
            }
            if key == "Icons.SaveableBadge" {
                assert!(
                    pixels
                        .iter()
                        .all(|p| p[3] <= 77 && p[..3].iter().all(|&v| v <= p[3]))
                );
            }
        }
    }
    Ok(())
}

/// Verify the border and outline preserve the previously painted client and clipping area.
fn check_window_frame() -> Result<(), String> {
    use slate_core::{FSlateWindowElementList, SWindow, style::FStyleColors as Style};
    let mut list = FSlateWindowElementList::new(48, 32);
    list.fill(list.bounds, 0x123456);
    SWindow::paint_frame(&mut list);
    assert_eq!(list.clip, list.bounds);
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    let frame = renderer
        .draw(&list)
        .map_err(|e| format!("Render frame: {e}"))?;
    for (x, color) in [
        (0, Style::WINDOW_BORDER),
        (1, Style::WINDOW_BORDER),
        (2, Style::INPUT_OUTLINE),
        (3, 0x123456),
    ] {
        let at = (16 * 48 + x) * 4;
        assert_eq!(&frame[at..at + 4], &(color | 0xff000000).to_le_bytes());
    }
    Ok(())
}

/// Compare white glyphs on opaque black to the same atlas coverage over a viewport.
fn check_text_coverage() -> Result<(), String> {
    let mut list = slate_core::FSlateWindowElementList::new(128, 32);
    list.fill(slate_core::Rect::new(0, 0, 64, 32), 0);
    list.viewport(slate_core::Rect::new(64, 0, 128, 32));
    for x in [2, 66] {
        list.styled_text(
            slate_core::Point { x, y: 22 },
            "Aa文",
            slate_core::font::FSlateFontInfo::NORMAL,
            0xffffff,
        );
    }
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    let frame = renderer
        .draw(&list)
        .map_err(|e| format!("Render text: {e}"))?;
    let mut edges = 0;
    for row in frame.as_chunks::<512>().0 {
        let (panel, view) = row.split_at(64 * 4);
        for (&a, &b) in panel.as_chunks::<4>().0.iter().zip(view.as_chunks::<4>().0) {
            let alpha = b[3];
            assert_eq!(a, [alpha, alpha, alpha, 255]);
            assert_eq!(b, [alpha; 4]);
            edges += usize::from((1..255).contains(&alpha));
        }
    }
    assert!(edges > 0);
    Ok(())
}

/// Move outside the console while dragging and replace the selected command.
fn check_field_drag() -> Result<(), String> {
    use level_editor::{Action, SLevelEditor};
    use slate_core::{FSlateDrawElement as Draw, Point};
    let mut editor = SLevelEditor::new("Input".into());
    editor.execute(Action::Console);
    for ch in "stat 中文".chars() {
        editor.character(ch);
    }
    let point = Point { x: 0, y: 0 };
    let canvas = editor.paint(1920, 1080, point);
    let field = canvas.anchor(Action::Console).ok_or("Missing console")?;
    assert!(editor.place_cursor(&canvas, Action::Console, field.max.x, false));
    assert!(editor.place_cursor(&canvas, Action::Console, field.min.x - 100, true));
    editor.character('测');
    assert!(editor.restore_text(false));
    let original = editor.paint(1920, 1080, point);
    assert!(
        original
            .draw
            .elements
            .iter()
            .any(|(_, el)| matches!(el, Draw::Font(_, text, _, _) if text=="stat 中文"))
    );
    assert!(editor.restore_text(true));
    let after = editor.paint(1920, 1080, point);
    editor.select_text(65);
    assert!(editor.copy_text(true, |_| Err("Busy".into())).is_err());
    let mut copied = String::new();
    editor
        .copy_text(true, |s| {
            copied = s.to_owned();
            Ok(())
        })
        .map_err(|e| format!("Cut command: {e}"))?;
    assert_eq!(copied, "测");
    editor
        .paste_text(|| Ok(Some(copied)))
        .map_err(|e| format!("Restore command: {e}"))?;
    editor.blur();
    assert!(!editor.restore_text(false));
    editor
        .paste_text(|| Err("Unfocused clipboard read".into()))
        .map_err(|e| format!("Clipboard focus check: {e}"))?;
    assert!(
        after
            .draw
            .elements
            .iter()
            .any(|(_, el)| matches!(el, Draw::Font(_, text, _, _) if text=="测"))
    );
    Ok(())
}

/// Click between ideographs in a kerning-sensitive run at multiple desktop densities.
fn check_text_clicks() -> Result<(), String> {
    use slate_core::{FSlateDrawElement as Draw, FSlateLayoutTransform, Point, Rect};
    for dpi in [96, 144, 192] {
        let mut ui = slate::SCanvas::new(128, 28, Point { x: 0, y: 0 });
        ui.transform = FSlateLayoutTransform::new(dpi).map_err(|e| format!("Scale {dpi}: {e}"))?;
        let mut field = slate::SSearchBox::default();
        field.focused = true;
        let prefix = "WWWiii AVAV Outliner 中";
        field.set_text(&format!("{prefix}文W"));
        field.paint(&mut ui, Rect::new(0, 0, 128, 28), "Search", 1, 2);
        let (origin, font) = ui
            .draw
            .elements
            .iter()
            .find_map(|(_, el)| match el {
                Draw::Font(point, text, font, _) if text == field.text() => Some((point.x, *font)),
                _ => None,
            })
            .ok_or("Missing editable text")?;
        assert!(origin < 0);
        let x = origin
            + ui.transform
                .measure(prefix, font)
                .ok_or("Missing prefix metrics")?
                .0;
        assert_eq!(ui.at(Point { x, y: 14 }), Some(1));
        field.place_cursor(&ui, 1, x, false);
        let before = origin
            + ui.transform
                .measure("WWWiii AVAV Outliner ", font)
                .ok_or("Missing initial metrics")?
                .0;
        field.place_cursor(&ui, 1, before, true);
        assert!(field.insert('中'));
        assert_eq!(field.text(), format!("{prefix}文W"));
        assert!(field.insert('!'));
        assert_eq!(field.text(), format!("{prefix}!文W"));
        field.place_cursor(&ui, 1, i32::MAX, false);
        assert!(field.insert('?'));
        assert_eq!(field.text(), format!("{prefix}!文W?"));
    }
    Ok(())
}

/// Check scrolling and caret placement without inserting synthetic glyphs into the command.
fn check_console_caret() {
    use slate_core::{FSlateDrawElement as Draw, Point, Rect};
    let mut field = slate::SSearchBox::default();
    field.focused = true;
    let command = "stat 中文 WWiiii 123456789";
    for ch in command.chars() {
        assert!(field.insert(ch));
    }
    let draw = |field: &slate::SSearchBox| {
        let mut ui = slate::SCanvas::new(96, 24, Point { x: 0, y: 0 });
        field.paint_console(&mut ui, Rect::new(0, 0, 96, 24), "Command", 1, 2);
        assert!(ui.draw.elements.iter().any(|(_,el)| matches!(el,Draw::Font(_,text,font,_) if text==command && font.typeface==slate_core::font::Typeface::Mono)));
        assert!(
            !ui.draw
                .elements
                .iter()
                .any(|(_, el)| matches!(el, Draw::Brush(..)))
        );
        ui.draw
            .elements
            .into_iter()
            .find_map(|(clip, el)| match el {
                Draw::Box(caret, _) if caret.width() <= 2 => {
                    Some((caret.min.x - clip.min.x, clip.max.x - caret.max.x))
                }
                _ => None,
            })
    };
    assert!(matches!(draw(&field),Some((left,0)) if left>0));
    field.key(36);
    assert!(matches!(draw(&field),Some((0,right)) if right>0));
    field.key(13);
    assert!(draw(&field).is_none());
}

/// Reopen a project to exercise settings persistence outside the fast test suite.
fn scale_preference() -> Result<(), String> {
    use level_editor::{Action, SLevelEditor};
    use std::fs;
    use ue_core::config::FConfigFile;
    let root = std::env::current_dir()
        .map_err(|e| format!("Find test directory: {e}"))?
        .join("target")
        .join(format!("ScaleLock-{}", std::process::id()));
    fs::create_dir(&root).map_err(|e| format!("Create isolated project: {e}"))?;
    let result = (|| -> Result<(), String> {
        let project = root.join("ScaleLock.uproject");
        fs::write(&project, br#"{"FileVersion":3}"#)
            .map_err(|e| format!("Write descriptor: {e}"))?;
        fs::create_dir(root.join("Config")).map_err(|e| format!("Create defaults: {e}"))?;
        fs::write(
            root.join("Config/DefaultEditorPerProjectUserSettings.ini"),
            b"[SelectionDetails]\nPreserveScaleRatio=True\n",
        )
        .map_err(|e| format!("Write defaults: {e}"))?;
        let path = root.join("Saved/Config/WindowsEditor/EditorPerProjectUserSettings.ini");
        if let Some(engine) = std::env::var_os("UE_ENGINE_DIR").filter(|s| !s.is_empty()) {
            use level_editor::Panel;
            use slate_core::{Point, Rect};
            let defaults = std::path::Path::new(&engine).join("Config/Layouts/DefaultLayout.ini");
            let saved = root.join("EditorLayout.ini");
            let mut editor = SLevelEditor::new("Layout".into());
            editor
                .restore_layout(&defaults, &saved)
                .map_err(|e| format!("Load native default: {e}"))?;
            let bounds = Rect::new(0, 0, 1280, 720);
            let panel = |e: &SLevelEditor, tab| e.panel(bounds.width(), bounds.height(), tab);
            assert!(panel(&editor, Panel::Content).is_none());
            let reveal = Action::HideViewportTabs(false);
            let before = editor.view(1280, 720).rect;
            let hidden = editor.paint(1280, 720, bounds.min);
            let corner = hidden.anchor(reveal).ok_or("Missing viewport tab reveal")?;
            assert_eq!((corner.width(), corner.height()), (8, 8));
            editor.execute(hidden.at(corner.min).ok_or("Inactive tab reveal")?);
            let shown = editor.paint(1280, 720, bounds.min);
            let tab = shown
                .anchor(Action::ViewportTab(true))
                .ok_or("Missing viewport header")?;
            assert_eq!(
                editor.view(1280, 720).rect.min.y - before.min.y,
                tab.height()
            );
            editor
                .save_layout()
                .map_err(|e| format!("Save tab visibility: {e}"))?;
            editor
                .restore_layout(&defaults, &saved)
                .map_err(|e| format!("Read tab visibility: {e}"))?;
            assert!(editor.paint(1280, 720, bounds.min).anchor(reveal).is_none());
            editor.execute(Action::ViewportTab(false));
            assert!(editor.views(1280, 720).is_empty());
            editor.execute(Action::ViewportTab(true));
            editor.open_menu(30, Some(tab));
            let menu = editor.paint(1280, 720, bounds.min);
            let hide = menu
                .anchor(Action::HideViewportTabs(true))
                .ok_or("Missing Hide Tabs")?;
            editor.execute(menu.at(hide.min).ok_or("Inactive Hide Tabs")?);
            assert_eq!(editor.view(1280, 720).rect, before);
            let side = panel(&editor, Panel::Outliner).ok_or("Missing native outliner")?;
            editor.execute(Action::HidePanelTabs(Panel::Outliner, true));
            let at = Point {
                x: side.min.x - 2,
                y: side.min.y + 30,
            };
            let end = Point { x: at.x - 75, ..at };
            editor.begin_dock(bounds, at, Action::Resize(0));
            editor.end_dock(bounds, end);
            editor.execute(Action::Drawer);
            let content = panel(&editor, Panel::Content).ok_or("Missing browser")?;
            let details = panel(&editor, Panel::Details).ok_or("Missing native inspector")?;
            editor.begin_dock(bounds, content.min, Action::Tab(Panel::Content));
            editor.end_dock(
                bounds,
                Point {
                    x: details.min.x + 40,
                    y: details.min.y + 80,
                },
            );
            let moved = panel(&editor, Panel::Content).ok_or("Lost browser on drop")?;
            assert_eq!(moved, details);
            assert_eq!(moved.min.x, side.min.x - 75);
            editor
                .save_layout()
                .map_err(|e| format!("Save native layout: {e}"))?;
            let mut reopened = SLevelEditor::new("Reopen".into());
            reopened
                .restore_layout(&defaults, &saved)
                .map_err(|e| format!("Restore saved layout: {e}"))?;
            assert_eq!(panel(&reopened, Panel::Content), Some(moved));
            let reveal = Action::HidePanelTabs(Panel::Outliner, false);
            let window = reopened.paint(1280, 720, bounds.min);
            let button = window
                .anchor(reveal)
                .ok_or("Missing persisted Outliner reveal")?;
            reopened.execute(window.at(button.min).ok_or("Inactive Outliner reveal")?);
            assert!(
                reopened
                    .paint(1280, 720, bounds.min)
                    .anchor(Action::Tab(Panel::Outliner))
                    .is_some()
            );
            assert!(panel(&reopened, Panel::Details).is_none());
            reopened.execute(Action::Close(Panel::Content));
            assert_eq!(panel(&reopened, Panel::Details), Some(moved));
            let text = fs::read_to_string(&saved).map_err(|e| format!("Read test layout: {e}"))?;
            assert!(text.contains("WorldSettingsTab"));
            let unsupported = text.replacen("Orient_Horizontal", "Orient_Vertical", 1);
            fs::write(&saved, &unsupported)
                .map_err(|e| format!("Prepare unsupported layout: {e}"))?;
            assert!(reopened.restore_layout(&defaults, &saved).is_err());
            reopened.execute(Action::ResetLayout);
            reopened
                .save_layout()
                .map_err(|e| format!("Check detached layout: {e}"))?;
            let after =
                fs::read_to_string(&saved).map_err(|e| format!("Check unsupported layout: {e}"))?;
            assert_eq!(after, unsupported);
        }
        {
            use level_editor::ELevelViewportType as View;
            use slate_core::{Point, Rect};
            let bounds = Rect::new(0, 0, 1280, 720);
            let section = "/Script/UnrealEd.LevelEditorViewportSettings";
            let mut config = FConfigFile::default();
            for (index, kind) in [(3, "LVT_OrthoXY"), (0, "LVT_OrthoNegativeYZ")] {
                let entry = format!(
                    "(ConfigName=\"FourPanes2x2.Viewport 1.Viewport{index}\",ConfigSettings=(ViewportType={kind},FOVAngle=87.0))"
                );
                config
                    .update_array_entry(section, "PerInstanceSettings", None, &entry)
                    .map_err(|e| format!("Seed pane settings: {e}"))?;
            }
            config
                .save_settings(&path)
                .map_err(|e| format!("Seed editor settings: {e}"))?;
            let reopen = || -> Result<SLevelEditor, String> {
                let mut editor = SLevelEditor::new("Layout".into());
                editor
                    .open_project(&project, None)
                    .map_err(|e| format!("Reopen viewport project: {e}"))?;
                Ok(editor)
            };
            let mut editor = reopen().map_err(|e| format!("Initial layout: {e}"))?;
            editor.execute(Action::ToggleMaximize);
            let top = editor.views(1280, 720)[1].rect;
            let pos = Point {
                x: top.max.x + 1,
                y: top.min.y,
            };
            editor.begin_dock(bounds, pos, Action::Resize(3));
            editor.end_dock(
                bounds,
                Point {
                    x: pos.x + 91,
                    ..pos
                },
            );
            let width = editor.views(1280, 720)[1].rect.width();
            editor
                .save_layout()
                .map_err(|e| format!("Save split: {e}"))?;
            let mut editor = reopen().map_err(|e| format!("Restore split: {e}"))?;
            let views = editor.views(1280, 720);
            assert_eq!(views.len(), 4);
            assert!((views[1].rect.width() - width).abs() <= 1);
            editor.focus_viewport(bounds, views[1].rect.min);
            editor.execute(Action::Projection(View::Bottom));
            editor.execute(Action::ToggleMaximize);
            editor
                .save_layout()
                .map_err(|e| format!("Save maximized bottom: {e}"))?;
            let restored = reopen().map_err(|e| format!("Restore maximized pane: {e}"))?;
            assert_eq!(restored.views(1280, 720).len(), 1);
            assert_eq!(restored.view(1280, 720).forward, [0., 0., 1.]);
            let file = FConfigFile::read(&path).map_err(|e| format!("Check saved panes: {e}"))?;
            let entries = file.repeated(section, "PerInstanceSettings");
            assert_eq!(entries.len(), 2);
            assert!(entries.iter().all(|s| s.contains("FOVAngle=87.0")));
            assert!(entries[1].contains("ViewportType=LVT_OrthoNegativeYZ"));
            use level_editor::EViewportConfig as Layout;
            let mut editor = restored;
            for (layout, axis) in [(Layout::TwoPanesHoriz, 0), (Layout::TwoPanesVert, 1)] {
                editor.execute(Action::ViewportConfig(layout));
                let views = editor.views(1280, 720);
                assert_eq!(views.len(), 2);
                assert!(!views[0].parallel && views[1].parallel);
                let edge = views[1].rect.max;
                let cursor = if axis == 0 {
                    assert!(edge.x < views[0].rect.min.x);
                    Point {
                        x: edge.x + 1,
                        y: edge.y - 1,
                    }
                } else {
                    assert!(edge.y < views[0].rect.min.y);
                    Point {
                        x: edge.x - 1,
                        y: edge.y + 1,
                    }
                };
                let frame = editor.paint(1280, 720, cursor);
                let drag = Action::Resize(3 + axis);
                assert!(frame.at(cursor) == Some(drag));
                editor.begin_dock(bounds, cursor, drag);
                editor.end_dock(
                    bounds,
                    Point {
                        x: cursor.x + 41,
                        y: cursor.y + 41,
                    },
                );
                let changed = editor.views(1280, 720)[1].rect;
                assert_ne!(changed, views[1].rect);
                editor.focus_viewport(bounds, changed.min);
                editor.execute(Action::Projection(View::Bottom));
                editor
                    .save_layout()
                    .map_err(|e| format!("Save {layout:?}: {e}"))?;
                editor = reopen().map_err(|e| format!("Restore {layout:?}: {e}"))?;
                let restored = editor.views(1280, 720);
                assert_eq!(restored.len(), 2);
                assert_eq!(restored[1].rect, changed);
                assert_eq!(restored[1].forward, [0., 0., 1.]);
            }
            for (layout, horizontal, first, count) in [
                (Layout::ThreePanesLeft, true, true, 3),
                (Layout::FourPanesLeft, true, true, 4),
                (Layout::ThreePanesRight, true, false, 3),
                (Layout::FourPanesRight, true, false, 4),
                (Layout::ThreePanesTop, false, true, 3),
                (Layout::FourPanesTop, false, true, 4),
                (Layout::ThreePanesBottom, false, false, 3),
                (Layout::FourPanesBottom, false, false, 4),
            ] {
                editor.execute(Action::ViewportConfig(layout));
                let views = editor.views(1280, 720);
                assert_eq!(views.len(), count);
                let [large, a, b] = [views[0].rect, views[1].rect, views[2].rect];
                assert!(!views[0].parallel && views[1].parallel && views[2].parallel);
                if horizontal {
                    assert_eq!(large.min.x < a.min.x, first);
                    assert!(a.max.y < b.min.y && large.height() > a.height());
                } else {
                    assert_eq!(large.min.y < a.min.y, first);
                    assert!(a.max.x < b.min.x && large.width() > a.width());
                }
                for axis in 0..count - 1 {
                    let frame = editor.paint(1280, 720, bounds.min);
                    let fixed = frame.anchor(Action::Resize(5));
                    let drag = Action::Resize(3 + axis);
                    let start = frame
                        .anchor(drag)
                        .ok_or("Missing nested viewport divider")?
                        .min;
                    editor.begin_dock(bounds, start, drag);
                    editor.end_dock(
                        bounds,
                        Point {
                            x: start.x + 19,
                            y: start.y + 31,
                        },
                    );
                    if count == 4 && axis == usize::from(horizontal) {
                        let after = editor.paint(1280, 720, bounds.min);
                        assert_eq!(fixed, after.anchor(Action::Resize(5)));
                    }
                }
                let changed = editor.views(1280, 720);
                assert_ne!(changed[1].rect, a);
                editor
                    .save_layout()
                    .map_err(|e| format!("Save {layout:?}: {e}"))?;
                editor = reopen().map_err(|e| format!("Restore {layout:?}: {e}"))?;
                assert!(
                    editor
                        .views(1280, 720)
                        .iter()
                        .map(|v| v.rect)
                        .eq(changed.iter().map(|v| v.rect))
                );
            }
            editor.execute(Action::ViewportConfig(Layout::OnePane));
            editor
                .save_layout()
                .map_err(|e| format!("Save single pane: {e}"))?;
            let mut single = reopen().map_err(|e| format!("Reopen single pane: {e}"))?;
            single.execute(Action::ToggleMaximize);
            assert_eq!(single.views(1280, 720).len(), 1);
            assert!(
                single
                    .paint(1280, 720, bounds.min)
                    .anchor(Action::ToggleMaximize)
                    .is_none()
            );
        }
        {
            use slate_core::Point;
            let recent = root.join("Recent Project.uproject");
            fs::copy(&project, &recent).map_err(|e| format!("Seed second project: {e}"))?;
            let settings = root.join("Config/DefaultEditorSettings.ini");
            let descriptor = recent.to_string_lossy().replace('\\', "/");
            fs::write(settings,format!("[/Script/UnrealEd.EditorSettings]\nRecentlyOpenedProjectFiles=(ProjectName=\"{descriptor}\",LastOpenTime=2026.01.01-12.00.00)\n"))
                .map_err(|e|format!("Seed recent project list: {e}"))?;
            let mut editor = SLevelEditor::new("Home".into());
            editor
                .open_project(&project, None)
                .map_err(|e| format!("Load home project: {e}"))?;
            editor
                .apply_performance_settings(false, Some(&project))
                .map_err(|e| format!("Load project history: {e}"))?;
            let cursor = Point { x: 0, y: 0 };
            let scene = editor.view(1280, 720);
            let selection = editor.selected;
            let tab = editor
                .paint(1280, 720, cursor)
                .anchor(Action::HomeTab)
                .ok_or("Missing home tab")?;
            assert!(editor.paint(1280, 720, tab.min).at(tab.min) == Some(Action::HomeTab));
            editor.execute(Action::HomeTab);
            let home = editor.paint(1280, 720, cursor);
            assert!(home.anchor(Action::Orbit).is_none());
            assert!(home.anchor(Action::LevelTab).is_some());
            let other = home
                .anchor(Action::OpenRecent(1))
                .ok_or("Missing recent project card")?;
            assert!(home.at(other.min) == Some(Action::OpenRecent(1)));
            editor.execute(Action::OpenRecent(1));
            assert_eq!(editor.home.request.take(), Some(recent));
            editor.execute(Action::OpenRecent(0));
            assert!(!editor.home.active);
            assert_eq!(editor.view(1280, 720).origin, scene.origin);
            assert_eq!(editor.view(1280, 720).forward, scene.forward);
            assert_eq!(editor.selected, selection);
        }
        for expected in [false, true] {
            let mut editor = SLevelEditor::new("ScaleLock".into());
            editor
                .open_project(&project, None)
                .map_err(|e| format!("Open test project: {e}"))?;
            editor.execute(Action::PreserveScaleRatio);
            let cfg =
                FConfigFile::read(&path).map_err(|e| format!("Read persisted preference: {e}"))?;
            if cfg.get_bool("SelectionDetails", "PreserveScaleRatio") != Some(expected) {
                return Err(format!("Expected scale lock {expected}"));
            }
        }
        Ok(())
    })();
    fs::remove_dir_all(&root)
        .map_err(|e| format!("Clean isolated project: {e}, check: {result:?}"))?;
    result
}

/// Exercise clipped and translucent gradient stops on both axes.
fn gradient() -> Result<(), String> {
    use slate_core::{FSlateWindowElementList, Rect};
    let mut list = FSlateWindowElementList::new(5, 5);
    list.viewport(list.bounds);
    list.set_clip(Rect::new(1, 0, 4, 1));
    list.gradient(
        Rect::new(0, 0, 5, 1),
        &[0xff0000, 0xffff0000, 0xff0000],
        true,
    );
    list.set_clip(list.bounds);
    list.gradient(Rect::new(4, 0, 5, 5), &[0xff000000, 0xffffffff], false);
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    let pixels = renderer
        .draw(&list)
        .map_err(|e| format!("Rasterize gradient: {e}"))?;
    assert_eq!(pixels[..4], [0; 4]);
    assert_eq!(pixels[4..8], [0, 0, 153, 153]);
    assert_eq!(pixels[8..12], [0, 0, 255, 255]);
    assert_eq!(pixels[12..16], pixels[4..8]);
    assert_eq!(pixels[56..60], [188, 188, 188, 255]);
    Ok(())
}

/// Decode a generated PNG and check scaled sampling, clip bounds and alpha blending.
fn sample_image() -> Result<slate_core::FObjectThumbnail, String> {
    let mut compressed = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut compressed, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG header failed: {e}"))?;
        writer
            .write_image_data(&[255, 0, 0, 255, 0, 0, 255, 128])
            .map_err(|e| format!("PNG samples failed: {e}"))?;
        writer
            .finish()
            .map_err(|e| format!("PNG finish failed: {e}"))?;
    }
    let source = slate_core::FObjectThumbnail {
        width: 2,
        height: 1,
        encoding: ue_core::thumbnail::EThumbnailPayload::Png,
        swap_red_blue: false,
        compressed,
    };
    Ok(source)
}

/// Exercise channel order, clipping and retained thumbnails.
fn thumbnail() -> Result<(), String> {
    let source = sample_image().map_err(|e| format!("Prepare thumbnail: {e}"))?;
    let mut list = slate_core::FSlateWindowElementList::new(4, 1);
    list.fill(list.bounds, 0);
    list.set_clip(slate_core::Rect::new(1, 0, 3, 1));
    let swapped = std::sync::Arc::new(slate_core::FObjectThumbnail {
        swap_red_blue: true,
        compressed: source.compressed.clone(),
        ..source
    });
    list.image(list.bounds, std::sync::Arc::new(source));
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    for _ in 0..2 {
        let frame = renderer
            .draw(&list)
            .map_err(|e| format!("PNG raster failed: {e}"))?;
        assert_eq!(
            frame,
            &[0, 0, 0, 255, 0, 0, 255, 255, 128, 0, 0, 255, 0, 0, 0, 255]
        );
    }
    let mut mask = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut mask, 4, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("Mask header: {e}"))?;
        writer
            .write_image_data(&[
                255, 255, 255, 0, 255, 255, 255, 1, 255, 255, 255, 127, 255, 255, 255, 128,
            ])
            .map_err(|e| format!("Mask coverage: {e}"))?;
        writer.finish().map_err(|e| format!("Finish mask: {e}"))?;
    }
    let mut masked = slate::SCanvas::new(4, 1, slate_core::Point { x: 0, y: 0 });
    masked.hit(masked.draw.bounds, 1);
    masked.draw.viewport(masked.draw.bounds);
    masked.sprite(
        masked.draw.bounds,
        std::sync::Arc::new(slate_core::FObjectThumbnail {
            width: 4,
            height: 1,
            encoding: ue_core::thumbnail::EThumbnailPayload::Png,
            swap_red_blue: false,
            compressed: mask,
        }),
        2,
    );
    assert_eq!(
        renderer
            .draw(&masked.draw)
            .map_err(|e| format!("Mask test: {e}"))?,
        &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255]
    );
    for (x, expected) in [(0, 1), (1, 2), (2, 2), (3, 2)] {
        let pixel = slate_core::Point { x, y: 0 };
        assert_eq!(
            masked.hit_test(pixel, |rect, source| renderer
                .sprite_hit(rect, source, pixel)),
            Some(expected)
        );
    }
    for x in [0, 3] {
        let pixel = slate_core::Point { x, y: 0 };
        let legend = masked.sprite_legend(
            pixel,
            |r, image| renderer.sprite_hit(r, image, pixel),
            |_| Some((slate::Icon::Light, "Sky", "Light")),
        );
        assert_eq!(legend.is_some(), x == 3);
    }
    masked.hit(masked.draw.bounds, 3);
    assert!(
        masked
            .sprite_legend(
                slate_core::Point { x: 3, y: 0 },
                |_, _| true,
                |_| Some((slate::Icon::Light, "Sky", "Light"))
            )
            .is_none()
    );
    assert_eq!(
        masked.hit_test(slate_core::Point { x: 0, y: 0 }, |_, _| false),
        Some(3)
    );
    let mut sprites = slate_core::FSlateWindowElementList::new(4, 1);
    sprites.sprite(slate_core::Rect::new(0, 0, 1, 1), swapped.clone());
    sprites.sprite(slate_core::Rect::new(1, 0, 4, 1), swapped.clone());
    for _ in 0..2 {
        let pixels = renderer
            .draw(&sprites)
            .map_err(|e| format!("Filter sprite: {e}"))?;
        for i in [0, 2] {
            let pixel = &pixels[4 * i..4 * i + 4];
            assert!((187..=189).contains(&pixel[0]));
            assert!((187..=189).contains(&pixel[2]));
            assert_eq!(pixel[3], 255);
        }
        assert_eq!(&pixels[12..16], &[0, 0, 255, 255]);
    }
    let mut clipped = slate_core::FSlateWindowElementList::new(2, 1);
    clipped.sprite(slate_core::Rect::new(-1, 0, 2, 1), swapped.clone());
    let pixels = renderer
        .draw(&clipped)
        .map_err(|e| format!("Clip cached sprite: {e}"))?;
    assert!((187..=189).contains(&pixels[0]));
    assert_eq!(&pixels[4..], &[0, 0, 255, 255]);
    use slate_core::EImageChannel as Channel;
    for (channel, expected) in [
        (Channel::Red, [0, 255]),
        (Channel::Green, [0, 0]),
        (Channel::Blue, [255, 0]),
        (Channel::Alpha, [255, 128]),
    ] {
        let mut view = slate_core::FSlateWindowElementList::new(2, 1);
        view.image_channel(view.bounds, swapped.clone(), channel);
        let pixels = renderer
            .draw(&view)
            .map_err(|e| format!("Channel {channel:?} failed: {e}"))?;
        assert_eq!(pixels.len(), 8);
        for (&pixel, v) in pixels.as_chunks::<4>().0.iter().zip(expected) {
            assert_eq!(pixel, [v, v, v, 255]);
        }
    }
    Ok(())
}

/// Verify that drop previews and active headers follow the resulting dock geometry.
fn docking() -> Result<(), String> {
    use level_editor::{Action, Panel, SLevelEditor};
    use slate_core::{Point, Rect};
    let mut editor = SLevelEditor::new("Headless".into());
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    let b = Rect::new(0, 0, 1920, 1080);
    let start = Point { x: 60, y: 794 };
    let end = Point { x: 1700, y: 660 };
    let accent = [0xe0, 0x70, 0x00, 0xff];
    let offset = |x: usize, y: usize| 4 * (1920 * y + x);
    editor.begin_dock(b, start, Action::Tab(Panel::Content));
    let preview = editor.paint(b.width(), b.height(), end);
    let frame = renderer
        .draw(&preview.draw)
        .map_err(|e| format!("Preview raster failed: {e}"))?;
    let target = editor
        .panel(b.width(), b.height(), Panel::Details)
        .ok_or("Missing target stack")?;
    let outline = offset(target.min.x as usize, 680);
    assert_eq!(&frame[outline..outline + 4], &accent);
    editor.end_dock(b, end);
    let docked = editor.paint(b.width(), b.height(), end);
    let frame = renderer
        .draw(&docked.draw)
        .map_err(|e| format!("Stack raster failed: {e}"))?;
    assert_ne!(&frame[outline..outline + 4], &accent);
    let tab = offset(1660, target.min.y as usize);
    assert_eq!(&frame[tab..tab + 4], &accent);
    let scene = offset(900, 900);
    assert_eq!(frame[scene + 3], 0);
    Ok(())
}

/// Check clipped rounded corners and premultiplied coverage over a transparent viewport.
fn rounded() -> Result<(), String> {
    let mut list = slate_core::FSlateWindowElementList::new(12, 10);
    list.viewport(list.bounds);
    list.set_clip(slate_core::Rect::new(0, 0, 11, 10));
    list.rounded(list.bounds, 0xff0000, 20);
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    let frame = renderer
        .draw(&list)
        .map_err(|e| format!("Brush raster failed: {e}"))?;
    let pixel = |x: usize, y: usize| &frame[4 * (x + y * 12)..4 * (x + y * 12 + 1)];
    assert_eq!(pixel(0, 0), &[0; 4]);
    assert_eq!(pixel(5, 0), &[0, 0, 255, 255]);
    assert_eq!(pixel(11, 5), &[0; 4]);
    assert_eq!(pixel(2, 0), pixel(2, 9));
    assert!((1..255).contains(&pixel(2, 0)[3]));
    assert_eq!(pixel(2, 0)[2], pixel(2, 0)[3]);
    let mut tinted = slate_core::FSlateWindowElementList::new(12, 10);
    tinted.viewport(tinted.bounds);
    tinted.rounded_tint(tinted.bounds, 0xff0000, 4, 128);
    let result = renderer
        .draw(&tinted)
        .map_err(|e| format!("Tinted brush raster: {e}"))?;
    let center = 4 * (5 + 5 * 12);
    assert_eq!(&result[center..center + 4], &[0, 0, 128, 128]);
    Ok(())
}
/// Verify every red byte from two distinct upstream floating-point clear values.
fn external_clear() -> Result<(), String> {
    let mut shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Shader load failed: {e}"))?;
    let app = application_core::FWindowsApplication::with_title("UE-Rust | Shader validation")
        .map_err(|e| format!("Test window failed: {e}"))?;
    let (w, h) = app
        .window
        .size()
        .map_err(|e| format!("Window dimensions failed: {e}"))?;
    navigation::run(&app).map_err(|e| format!("Native navigation failed: {e}"))?;
    if let Some(root) = std::env::var_os("UE_ENGINE_DIR").filter(|p| !p.is_empty()) {
        let content = std::path::PathBuf::from(root).join("Content");
        level::run(&content).map_err(|e| format!("Persistent level: {e}"))?;
        let basic = content.join("BasicShapes/BasicShapeMaterial_Inst.uasset");
        if basic
            .try_exists()
            .map_err(|e| format!("Inspect engine instance: {e}"))?
        {
            let instance = ue_engine::material_input::FMaterialGraph::load(&basic, |name| {
                ue_core::paths::FPaths::engine_asset(&content, name)
                    .map_err(|e| format!("Find instance dependency {name}: {e}"))
            })
            .map_err(|e| format!("Read legacy instance: {e}"))?;
            assert_eq!(
                instance.layers,
                [
                    "/Engine/BasicShapes/BasicShapeMaterial_Inst",
                    "/Engine/BasicShapes/BasicShapeMaterial"
                ]
            );
            let inputs = instance
                .surface
                .map_err(|e| format!("Evaluate basic instance: {e}"))?
                .inputs;
            assert!(
                instance
                    .instances
                    .iter()
                    .flat_map(|i| &i.parameters)
                    .any(|p| {
                        p.info.name.eq_ignore_ascii_case("Roughness")
                            && p.value
                                == ue_engine::materials::FMaterialParameterValue::Scalar(
                                    inputs.roughness,
                                )
                    })
            );
        }
        let material = ue_engine::materials::FMaterialDefaultPaths::load(None)
            .map_err(|e| format!("Resolve default grid: {e}"))?
            .ok_or("Missing surface default")?;
        let asset = ue_core::paths::FPaths::engine_asset(&content, &material)
            .map_err(|e| format!("Resolve grid asset: {e}"))?
            .ok_or("Surface asset missing")?;
        let grid = ue_engine::material_input::FMaterialGraph::load(&asset, |name| {
            ue_core::paths::FPaths::engine_asset(&content, name)
                .map_err(|e| format!("Find grid dependency {name}: {e}"))
        })
        .map_err(|e| format!("Read grid asset: {e}"))?;
        assert_eq!(grid.layers, [material]);
        let grid = grid
            .surface
            .map_err(|e| format!("Compile default material: {e}"))?;
        let program = grid.program.as_ref().ok_or("No grid material program")?;
        assert!(program.normal_output.is_some() && program.roughness_output.is_some());
        assert!(program.instructions.iter().any(|r| r[0] == 14.));
        let shader = ue_engine::material_compiler::FMaterialShader::translate(program)
            .map_err(|e| format!("Translate world grid: {e}"))?;
        shaders.compute = shader_format_d3d::material_shader(&ubt::root(), &shader.source())
            .map_err(|e| format!("Build world grid permutation: {e}"))?;
        let mut backend = d3d12_rhi::FD3D12DynamicRHI::new(&app.window, &shaders)
            .map_err(|e| format!("Grid pipeline: {e}"))?;
        texture::grid(&mut backend, program)
            .map_err(|e| format!("World grid texture upload: {e}"))?;
        compare_grid(backend, w, h, grid, shader)
            .map_err(|e| format!("World grid rendering: {e}"))?;
        shaders = render_core::shader::FShaderMap::load(&ubt::root())
            .map_err(|e| format!("Reload global shaders: {e}"))?;
    }
    skinned_preview::run(&shaders).map_err(|e| format!("Depth-tested mesh preview: {e}"))?;
    texture_preview::run(&shaders).map_err(|e| format!("Hardware channel masks: {e}"))?;
    let mut device = d3d12_rhi::FD3D12DynamicRHI::new(&app.window, &shaders)
        .map_err(|e| format!("Clear PSO failed: {e}"))?;
    texture::run(&mut device).map_err(|e| format!("Texture transfer validation: {e}"))?;
    let mut values: Vec<u32> = (0..173).collect();
    device
        .clear_structured_uint(&mut values, 13..146, 0x1234abcd)
        .map_err(|e| format!("Structured UAV clear: {e}"))?;
    for (i, value) in values.into_iter().enumerate() {
        assert_eq!(
            value,
            if (13..146).contains(&i) {
                0x1234abcd
            } else {
                i as u32
            }
        );
    }
    let mut vectors = [[0u32; 4]; 67];
    let pattern = [1, 0x80000000, 0x7fc00000, u32::MAX];
    device
        .clear_structured_uint4(&mut vectors, 1..66, pattern)
        .map_err(|e| format!("Vector UAV clear: {e}"))?;
    assert_eq!(vectors[0], [0; 4]);
    assert!(vectors[1..66].iter().all(|v| *v == pattern));
    assert_eq!(vectors[66], [0; 4]);
    eprintln!("ClearCS verified bounded uint and uint4 writes and untouched neighbors");
    for red in [37_u8, 193] {
        let pixels = device
            .clear_visibility(f32::from(red) / 255., true)
            .map_err(|e| format!("Clear pass failed: {e}"))?
            .ok_or("Missing visibility readback")?;
        if pixels.len() != w as usize * h as usize * 4 {
            return Err(format!("Unexpected clear size {}", pixels.len()));
        }
        if let Some((i, p)) = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .find(|(_, p)| p[2] != red)
        {
            return Err(format!("Expected red {red} at pixel {i}, got {}", p[2]));
        }
        eprintln!("ClearPS verified {w}x{h} red={red}");
    }
    staged_scene(device, w, h, &app).map_err(|e| format!("Staged scene buffers: {e}"))
}

/// Compare the mounted engine grid in both evaluation paths on the same D3D12 device.
fn compare_grid(
    device: d3d12_rhi::FD3D12DynamicRHI,
    w: u32,
    h: u32,
    grid: ue_engine::material_input::FMaterialResource,
    shader: ue_engine::material_compiler::FMaterialShader,
) -> Result<(), String> {
    let mut renderer = renderer::FSceneRenderer::new(Box::new(device));
    let mut world = ue_engine::UWorld::default();
    use ue_engine::mesh;
    world.spawn_box("Grid probe", [50., 0., 50.], [202., 1., 202.]);
    let triangle = mesh::FMeshDescription {
        positions: vec![[-51., 0., -51.], [151., 0., -51.], [-51., 0., 151.]],
        triangles: vec![[0, 1, 2]],
        normals: vec![],
        tangents: Vec::new(),
        materials: vec![],
        polygon_groups: vec![],
        extra_uvs: Vec::new(),
        uv0: vec![[[0., 0.], [2., 0.], [0., 2.]]],
    };
    let transform = ue_core::transform::FTransform {
        translation: [0.; 3],
        rotation: ue_core::transform::FQuat::from_rotator([0.; 3]),
        scale: [1.; 3],
    };
    let mut component = mesh::FStaticMeshInstance::source("Grid".into(), &triangle, transform)
        .map_err(|e| format!("Build grid UV plane: {e}"))?;
    component.surface = Some(Ok(grid));
    world.geometry = Some(mesh::FStaticMeshScene {
        mode: mesh::EMeshView::Source,
        components: vec![Some(component)],
        unresolved: vec![],
    });
    let mut view = ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 64, 64), 0., 0., 1.);
    view.center = [32., 32.];
    view.focal = 768.;
    view.grid = false;
    gbuffer::run(&mut renderer, &view).map_err(|e| format!("Hardware GBuffer: {e}"))?;
    wireframe::run(&mut renderer, &view, &world).map_err(|e| format!("Hardware wireframe: {e}"))?;
    hit_proxy::run(&mut renderer, &view, &world).map_err(|e| format!("GPU selection: {e}"))?;

    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    let mut slate = vec![255; (w * h * 4) as usize];
    for line in slate.chunks_exact_mut(w as usize * 4).take(64) {
        line[..64 * 4].fill(0);
    }
    use ue_engine::ESceneTextureId as Channel;
    renderer.set_hardware_visualization(false);
    for channel in [Channel::BaseColor, Channel::Roughness, Channel::WorldNormal] {
        view.buffer = channel;
        renderer = renderer.with_material(None);
        let read = |r: &mut renderer::FSceneRenderer| {
            r.render(&view, &world, (w, h), &slate, true)
                .map_err(|e| format!("Read {channel:?}: {e}"))?
                .ok_or_else(|| "Missing grid readback".to_owned())
        };
        let dynamic = read(&mut renderer).map_err(|e| format!("Dynamic grid: {e}"))?;
        renderer = renderer.with_material(Some(shader.clone()));
        let compiled = read(&mut renderer).map_err(|e| format!("Compiled grid: {e}"))?;
        assert!(
            dynamic
                .iter()
                .zip(&compiled)
                .all(|(&a, &b)| a.abs_diff(b) <= 1),
            "Grid mismatch for {channel:?}"
        );
        assert!(
            compiled
                .chunks_exact(w as usize * 4)
                .take(64)
                .any(|row| row[..256]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[..3] != compiled[..3])),
            "Uniform grid {channel:?}"
        );
    }
    Ok(())
}

/// Exercise independent shader buffer updates through growth, reuse and shrinkage.
fn staged_scene(
    device: d3d12_rhi::FD3D12DynamicRHI,
    w: u32,
    h: u32,
    app: &application_core::FWindowsApplication,
) -> Result<(), String> {
    let mut renderer = renderer::FSceneRenderer::new(Box::new(device));
    navigation::resize(app, &mut renderer).map_err(|e| format!("Native swap chain resize: {e}"))?;
    let mut world = ue_engine::UWorld::basic();
    world.actors.clear();
    let mut view =
        ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, w as i32, h as i32), 0., 0., 1.);
    view.center = [w as f32 * 0.5, h as f32 * 0.5];
    let mut slate = vec![255; (w * h * 4) as usize];
    let center = ((h / 2 * w + w / 2) * 4) as usize;
    slate[center..center + 4].fill(0);
    let mut timings = renderer::FRenderTimings::default();
    assert!(
        renderer
            .render_timed(&[], &world, (w, h), &slate, true, &mut timings)
            .is_err()
    );
    slate[center..center + 4].copy_from_slice(&[90, 60, 30, 255]);
    let ui = renderer
        .render_timed(&[], &world, (w, h), &slate, true, &mut timings)
        .map_err(|e| format!("Draw opaque Slate window: {e}"))?
        .ok_or("Missing Slate capture")?;
    assert_eq!(ui, slate);
    slate[center] = 120;
    let patched = renderer
        .render_timed(&[], &world, (w, h), &slate, true, &mut timings)
        .map_err(|e| format!("Update one Slate page: {e}"))?
        .ok_or("Missing incremental Slate capture")?;
    assert_eq!(patched, slate);
    let partial = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing incremental upload counters")?;
    assert_eq!(partial.scene_upload_bytes, 0);
    assert_eq!(
        partial.slate_upload_bytes,
        (slate.len() - (center / 4096) * 4096).min(4096)
    );
    assert_eq!(timings.scene_bytes, 80);
    let gpu = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing Slate queue timings")?;
    assert!(gpu.primary.is_zero() && gpu.gather.is_zero() && gpu.filter.is_zero());
    renderer.backend.set_gpu_timing(true);
    assert!(
        renderer
            .render(&view, &world, (w, h), &slate, false)
            .map_err(|e| format!("Profile without readback: {e}"))?
            .is_none()
    );
    let stats = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing live GPU timings")?;
    assert!(stats.readback.is_zero() && !stats.composite.is_zero());
    renderer.backend.set_gpu_timing(false);
    renderer
        .render(&view, &world, (w, h), &slate, false)
        .map_err(|e| format!("Disable queue profiling: {e}"))?;
    assert!(renderer.backend.gpu_timings().is_none());
    slate[center..center + 4].fill(0);
    let mut samples = Vec::new();
    for i in 0..4u8 {
        match i {
            1 => {
                world.spawn_box("Test", [0.; 3], [100.; 3]);
            }
            2 => world.actors[0].location[0] += 400.,
            3 => world.actors.clear(),
            _ => {}
        }
        slate[0] = i * 50;
        let pixels = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Draw staged frame {i}: {e}"))?
            .ok_or("No staged scene readback")?;
        assert_eq!(pixels[0], slate[0]);
        samples.push(pixels[center..center + 3].to_vec());
    }
    world.spawn_box("FloorRenamed", [0.; 3], [100.; 3]);
    let renamed = renderer
        .render(&view, &world, (w, h), &slate, true)
        .map_err(|e| format!("Render renamed primitive: {e}"))?
        .ok_or("Missing rename readback")?;
    assert_eq!(&renamed[center..center + 3], samples[1]);
    world.actors.clear();
    assert_ne!(samples[0], samples[1]);
    assert_eq!(samples[0], samples[2]);
    assert_eq!(samples[0], samples[3]);
    let mut adjacent = view.clone();
    adjacent.rect = ue_core::FIntRect::new(0, 0, w as i32 / 2, h as i32);
    adjacent.center[0] = (w / 4) as f32;
    let left = ((h / 2 * w + w / 4) * 4) as usize;
    slate[left..left + 4].fill(0);
    world.spawn_box("Adjacent viewport", [0.; 3], [100.; 3]);
    let mut primary = view.clone();
    primary.rect.min.x = w as i32 / 2;
    primary.screen_percentage = 50;
    let family = renderer
        .render_timed(
            &[primary, adjacent],
            &world,
            (w, h),
            &slate,
            true,
            &mut Default::default(),
        )
        .map_err(|e| format!("Draw view family: {e}"))?
        .ok_or("Missing view family readback")?;
    let gpu = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing view family timestamps")?;
    assert!(!gpu.primary.is_zero() && !gpu.composite.is_zero());
    assert_eq!(family[left..left + 3], samples[1]);
    assert_eq!(family[left + 4..left + 8], slate[left + 4..left + 8]);
    assert_ne!(family[center..center + 3], samples[0]);
    slate[left..left + 4].fill(255);
    world.actors.clear();
    let original = view.rect;
    let (cx, cy) = ((w / 2) as i32, (h / 2) as i32);
    view.rect = ue_core::FIntRect::new(cx - 16, cy - 8, cx + 17, cy + 9);
    view.grid = false;
    for percentage in [50, 200, 25, 100] {
        view.screen_percentage = percentage;
        let sky = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Resolve sky at {percentage}%: {e}"))?
            .ok_or("Missing scaled sky")?;
        world.spawn_box("Scale probe", [0.; 3], [100.; 3]);
        let solid = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Resolve solid at {percentage}%: {e}"))?
            .ok_or("Missing scaled geometry")?;
        assert_ne!(sky[center..center + 3], solid[center..center + 3]);
        assert_eq!(solid[center + 4..center + 8], slate[center + 4..center + 8]);
        assert_eq!(solid[..4], slate[..4]);
        slate[center + 4] ^= 255;
        let repaint = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Repaint Slate at {percentage}%: {e}"))?
            .ok_or("Missing viewport repaint")?;
        assert_eq!(repaint[center..center + 4], solid[center..center + 4]);
        assert_eq!(
            repaint[center + 4..center + 8],
            slate[center + 4..center + 8]
        );
        slate[center + 4] ^= 255;
        world.actors.clear();
    }
    view.rect = original;
    world.spawn_box("Material probe", [0.; 3], [100.; 3]);
    view.surface_override = Some(ue_engine::material_input::FMaterialInputs {
        base_color: [1., 0., 0.],
        roughness: 0.25,
        metallic: 0.75,
        specular: 0.5,
    });
    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    slate[4..8].fill(0);
    use ue_engine::ESceneTextureId as Channel;
    view.buffer = Channel::BaseColor;
    // The near face is 1150 units forward even when the ray travels diagonally.
    for parallel in [false, true] {
        let mut probe = view.clone();
        probe.parallel = parallel;
        probe.focal = if parallel { 1. } else { 100. };
        probe.origin[0] = -575.;
        probe.center[0] -= if parallel { 575. } else { 50. };
        probe.preview_program = Some(std::sync::Arc::new(
            ue_engine::material_compiler::FMaterialProgram {
                instructions: vec![
                    [13., 0., 0., 0.],
                    [0., 4600., 4600., 4600.],
                    [7., 0., 1., 0.],
                ],
                color: 2,
                ..Default::default()
            },
        ));
        let pixels = renderer
            .render(&probe, &world, (w, h), &slate, true)
            .map_err(|e| format!("Render pixel depth (parallel={parallel}): {e}"))?
            .ok_or("Missing depth readback")?;
        let color = &pixels[center..center + 3];
        assert!(
            color.iter().all(|channel| channel.abs_diff(137) <= 1),
            "Pixel depth (parallel={parallel}): {color:?}"
        );
    }
    for (scale, expected) in [(0.001, 255_u8), (10., 137)] {
        let mut program = ue_engine::material_compiler::FMaterialProgram::default();
        let mut pixels = [[0, 0, 0, 255]; 4];
        pixels[0][2] = 255;
        let start = program
            .append_texture(2, 2, &pixels, false)
            .map_err(|e| format!("Upload mip fixture: {e}"))?;
        program.instructions = vec![
            [1., 0., 0., 0.],
            [3., 0., 0., 2.],
            [0., scale, scale, scale],
            [6., 1., 2., 0.],
            [0., 0.25, 0.25, 0.25],
            [4., 3., 4., 0.],
            [11., 5., 0., start as f32],
        ];
        program.color = 6;
        view.preview_program = Some(std::sync::Arc::new(program));
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Inspect texture footprint: {e}"))?
            .ok_or("Missing texture capture")?;
        assert!(
            frame[center + 2].abs_diff(expected) <= 2,
            "Scale {scale} returned {} expected {expected}",
            frame[center + 2]
        );
    }
    view.preview_program = Some(std::sync::Arc::new(
        ue_engine::material_compiler::FMaterialProgram {
            instructions: vec![
                [13., 0., 0., 0.],
                [0., 4600., 4600., 4600.],
                [7., 0., 1., 0.],
                [0., 1., 1., 1.],
                [5., 3., 2., 0.],
            ],
            color: 3,
            roughness_output: Some(4),
            metallic_output: Some(2),
            specular_output: Some(4),
            ..Default::default()
        },
    ));
    for (channel, expected) in [
        (Channel::Roughness, 225),
        (Channel::Metallic, 137),
        (Channel::Specular, 225),
        (Channel::BaseColor, 255),
    ] {
        view.buffer = channel;
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Render linked {channel:?}: {e}"))?
            .ok_or("No property capture")?;
        let pixel = &frame[center..center + 3];
        assert!(
            pixel.iter().all(|v| v.abs_diff(expected) <= 1),
            "{channel:?} received {pixel:?}"
        );
    }
    view.preview_program = None;
    for channel in Channel::CHANNELS {
        view.buffer = channel;
        let expected = match channel {
            Channel::BaseColor => [0u8, 0, 255],
            Channel::Roughness => [137; 3],
            Channel::Metallic => [225; 3],
            Channel::Specular => [188; 3],
            Channel::WorldNormal => [128, 0, 128],
            Channel::MaterialAO => [255; 3],
        };
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Inspect {channel:?}: {e}"))?
            .ok_or("No material buffer readback")?;
        assert_eq!(&frame[4..7], &[0; 3]);
        let actual = &frame[center..center + 3];
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(&a, b)| a.abs_diff(b) <= 1),
            "{channel:?} returned {actual:?}"
        );
    }
    {
        use ue_engine::mesh;
        let mut triangle = mesh::FMeshDescription {
            positions: vec![[-300., 0., -300.], [300., 0., -300.], [0., 0., 300.]],
            triangles: vec![[0, 1, 2]],
            normals: Vec::new(),
            tangents: Vec::new(),
            extra_uvs: Vec::new(),
            uv0: vec![],
            materials: vec![],
            polygon_groups: vec![],
        };
        let transform = ue_core::transform::FTransform {
            translation: [0.; 3],
            rotation: ue_core::transform::FQuat::from_rotator([0.; 3]),
            scale: [1.; 3],
        };
        view.buffer = Channel::WorldNormal;
        for expected in [[128_u8, 0, 128], [184, 13, 128]] {
            let component =
                mesh::FStaticMeshInstance::source("Normals".into(), &triangle, transform)
                    .map_err(|e| format!("Create smooth triangle: {e}"))?;
            world.geometry = Some(mesh::FStaticMeshScene {
                mode: mesh::EMeshView::Source,
                components: vec![Some(component)],
                unresolved: vec![],
            });
            let frame = renderer
                .render(&view, &world, (w, h), &slate, true)
                .map_err(|e| format!("Inspect shading normal: {e}"))?
                .ok_or("No normal buffer capture")?;
            let rgb = &frame[center..center + 3];
            assert!(
                rgb.iter().zip(expected).all(|(&x, y)| x.abs_diff(y) <= 2),
                "Normal {rgb:?}, expected {expected:?}"
            );
            triangle.normals = vec![[[0., -1., 0.], [0., -1., 0.], [0., -0.6, 0.8]]];
        }
        triangle.uv0 = vec![[[0., 0.], [1., 0.], [0., 1.]]];
        let component = mesh::FStaticMeshInstance::source("UV".into(), &triangle, transform)
            .map_err(|e| format!("Create UV triangle: {e}"))?;
        world
            .geometry
            .as_mut()
            .ok_or("Missing UV scene")?
            .components[0] = Some(component);
        for (world_space_normal, expected) in [(false, [128_u8, 128, 255]), (true, [128, 255, 128])]
        {
            let mut program = ue_engine::material_compiler::FMaterialProgram {
                instructions: vec![[12., 1., 1., 0.], [14., 0., 0., 0.]],
                color: 0,
                normal_output: Some(1),
                world_space_normal,
                ..Default::default()
            };
            let texel = if world_space_normal {
                [0, 255, 128, 255]
            } else {
                [0, 128, 255, 255]
            };
            program
                .append_texture(1, 1, &[texel], false)
                .map_err(|e| format!("Normal map fixture: {e}"))?;
            view.preview_program = Some(std::sync::Arc::new(program));
            let frame = renderer
                .render(&view, &world, (w, h), &slate, true)
                .map_err(|e| format!("Sample normal map: {e}"))?
                .ok_or("Missing normal map frame")?;
            let pixel = &frame[center..center + 3];
            assert!(
                pixel.iter().zip(expected).all(|(&x, y)| x.abs_diff(y) <= 2),
                "Normal map {pixel:?}"
            );
        }
        view.buffer = Channel::BaseColor;
        view.preview_program = Some(std::sync::Arc::new(
            ue_engine::material_compiler::FMaterialProgram {
                instructions: vec![[12., 2., 0.5, 0.]],
                color: 0,
                ..Default::default()
            },
        ));
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Inspect UV interpolation: {e}"))?
            .ok_or("Missing UV capture")?;
        let pixel = &frame[center..center + 3];
        assert!(
            pixel
                .iter()
                .zip([0, 137, 188])
                .all(|(&x, y)| x.abs_diff(y) <= 3),
            "UV returned {pixel:?}"
        );
        let mut mip = ue_engine::material_compiler::FMaterialProgram::default();
        let mut pixels = [[0, 0, 0, 255]; 4];
        pixels[0][2] = 255;
        let offset = mip
            .append_texture(2, 2, &pixels, false)
            .map_err(|e| format!("Encode UV mip fixture: {e}"))?;
        mip.instructions = vec![[12., 4096., 4096., 0.], [11., 0., 0., offset as f32]];
        mip.color = 1;
        view.preview_program = Some(std::sync::Arc::new(mip));
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Inspect mesh UV gradients: {e}"))?
            .ok_or("Missing UV mip capture")?;
        assert!(
            frame[center + 2].abs_diff(137) <= 2,
            "UV mip returned {}",
            frame[center + 2]
        );
        view.preview_program = None;
        world.geometry = None;
    }
    let mut light = ue_engine::directional_light::UDirectionalLightComponent::from_fields(
        &[],
        0,
        ue_core::transform::FQuat::from_rotator([0.; 3]),
    )
    .map_err(|e| format!("Create grading light: {e}"))?;
    light.direction = [0., -1., 0.];
    light.intensity = 4.;
    light.cast_shadows = false;
    world.partition = Some(Default::default());
    world
        .partition
        .as_mut()
        .ok_or("Missing lighting partition")?
        .lights
        .push(light);
    view.mode = ue_engine::EViewModeIndex::Lit;
    view.surface_override = Some(ue_engine::material_input::FMaterialInputs {
        base_color: [1., 0.55, 0.01],
        roughness: 0.8,
        metallic: 0.,
        specular: 0.5,
    });
    // Keep scene luminance fixed when comparing film curve permutations.
    view.post_process.auto_exposure_min_brightness = 1.;
    view.post_process.auto_exposure_max_brightness = 1.;
    let mut colors = Vec::new();
    for (bias, expand, blue) in [(0., 0., 0.), (0., 1., 0.), (0., 1., 0.6), (-3., 1., 0.6)] {
        view.post_process.auto_exposure_bias = bias;
        view.post_process.expand_gamut = expand;
        view.post_process.blue_correction = blue;
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Resolve film grading: {e}"))?
            .ok_or("No grading readback")?;
        assert_eq!(frame[..4], slate[..4]);
        colors.push(frame[center..center + 3].to_vec());
    }
    assert!(colors[1][0] < colors[0][0], "Gamut expansion: {colors:?}");
    assert_ne!(colors[2], colors[1], "Blue correction: {colors:?}");
    assert!(colors[3][1] < colors[2][1], "Exposure: {colors:?}");
    view.rect = ue_core::FIntRect::new(cx - 24, cy - 24, cx + 24, cy + 24);
    view.post_process.auto_exposure_bias = 0.;
    {
        use ue_engine::mesh;
        let mut geometry = mesh::FMeshDescription {
            positions: vec![
                [-300., 0., -300.],
                [300., 0., -300.],
                [0., 0., 300.],
                [100., -180., -80.],
                [100., -20., -80.],
                [100., -100., 80.],
            ],
            triangles: vec![[0, 1, 2], [3, 4, 5]],
            normals: vec![],
            tangents: Vec::new(),
            extra_uvs: Vec::new(),
            uv0: vec![],
            materials: vec![],
            polygon_groups: vec![],
        };
        let transform = ue_core::transform::FTransform {
            translation: [0.; 3],
            rotation: ue_core::transform::FQuat::from_rotator([0.; 3]),
            scale: [1.; 3],
        };
        let mut samples = Vec::new();
        let previous = world.actors[0].clone();
        let gi = view.post_process.lumen_gi;
        view.post_process.lumen_gi = false;
        for (shadows, blocked) in [(false, true), (true, true), (true, false)] {
            let sun = &mut world
                .partition
                .as_mut()
                .ok_or("No shadow fixture light")?
                .lights[0];
            let axis = std::f32::consts::FRAC_1_SQRT_2;
            sun.direction = [axis, -axis, 0.];
            sun.cast_shadows = shadows;
            if !blocked {
                geometry.triangles.truncate(1);
            }
            let component =
                mesh::FStaticMeshInstance::source("SelfShadow".into(), &geometry, transform)
                    .map_err(|e| format!("Build shadow fixture: {e}"))?;
            world.actors[0].location = component.center;
            world.actors[0].size = component.size;
            world.geometry = Some(mesh::FStaticMeshScene {
                mode: mesh::EMeshView::Source,
                components: vec![Some(component)],
                unresolved: vec![],
            });
            let frame = renderer
                .render(&view, &world, (w, h), &slate, true)
                .map_err(|e| format!("Trace self-shadow: {e}"))?
                .ok_or("Missing shadow readback")?;
            samples.push(frame[center + 2]);
        }
        assert!(
            samples[0] > samples[1] && samples[0].abs_diff(samples[2]) <= 1,
            "Same-instance shadow: {samples:?}"
        );
        world.geometry = None;
        world.actors[0] = previous;
        view.post_process.lumen_gi = gi;
    }
    world.spawn_box("Bounce surface", [0., -250., -100.], [800., 500., 20.]);
    let light = &mut world
        .partition
        .as_mut()
        .ok_or("Missing indirect light")?
        .lights[0];
    light.direction = [0., 0., 1.];
    light.cast_shadows = true;
    let mut samples = Vec::new();
    for (enabled, intensity, visible) in [
        (false, 1., true),
        (true, 1., true),
        (true, 0., true),
        (true, 1., false),
    ] {
        world.actors[1].visible = visible;
        view.post_process.lumen_gi = enabled;
        world
            .partition
            .as_mut()
            .ok_or("Missing probe scene")?
            .lights[0]
            .indirect_lighting_intensity = intensity;
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Sample bounce {intensity}: {e}"))?
            .ok_or("No indirect lighting readback")?;
        samples.push(frame[center + 2]);
    }
    assert!(samples[1] > samples[0], "No reflected light: {samples:?}");
    assert_eq!(samples[2], samples[0]);
    assert!(
        samples[3].abs_diff(samples[0]) <= 1,
        "Hidden reflector still contributes: {samples:?}"
    );
    let scene = world.partition.as_mut().ok_or("Missing sky test scene")?;
    scene.atmospheres.push(
        ue_engine::sky_atmosphere::USkyAtmosphereComponent::from_fields(&[], 0)
            .map_err(|e| format!("Probe atmosphere: {e}"))?,
    );
    scene.sky_lights.push(
        ue_engine::sky_light::USkyLightComponent::from_fields(&[], 0)
            .map_err(|e| format!("Probe sky light: {e}"))?,
    );
    scene.transforms.push(ue_core::transform::FTransform {
        translation: [0.; 3],
        rotation: ue_core::transform::FQuat::from_rotator([0.; 3]),
        scale: [1.; 3],
    });
    scene.lights[0].indirect_lighting_intensity = 0.;
    scene.lights[0].direction = [0., 0., 1.];
    scene.lights[0].atmosphere_sun_light = true;
    let mut dielectric = Vec::new();
    for specular in [0., 1.] {
        view.surface_override = Some(ue_engine::material_input::FMaterialInputs {
            base_color: [0.; 3],
            roughness: 0.7,
            metallic: 0.,
            specular,
        });
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Render dielectric reflection: {e}"))?
            .ok_or("Missing dielectric capture")?;
        dielectric.push(frame[center]);
    }
    assert!(
        dielectric[1] > dielectric[0],
        "Missing dielectric reflection: {dielectric:?}"
    );
    let mut metals = Vec::new();
    for albedo in [0., 0.9] {
        view.surface_override = Some(ue_engine::material_input::FMaterialInputs {
            base_color: [albedo; 3],
            roughness: 0.7,
            metallic: 1.,
            specular: 0.5,
        });
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Render sky reflection: {e}"))?
            .ok_or("Missing metal capture")?;
        metals.push(frame[center]);
    }
    assert!(
        metals[1] > metals[0],
        "Missing indirect metal reflection: {metals:?}"
    );
    view.surface_override = Some(ue_engine::material_input::FMaterialInputs {
        base_color: [0.6; 3],
        roughness: 1.,
        metallic: 0.,
        specular: 0.5,
    });
    let roof = world.spawn_box("Sky blocker", [0., -200., 95.], [3000., 3000., 10.]);
    let mut samples = Vec::new();
    for (visible, direction) in [
        (false, [0., 0., 1.]),
        (true, [0., 0., 1.]),
        (true, [0., -1., 0.]),
    ] {
        world.actors[roof].visible = visible;
        let sun = &mut world
            .partition
            .as_mut()
            .ok_or("Missing probe light")?
            .lights[0];
        sun.direction = direction;
        sun.atmosphere_sun_light = direction[2] > 0.;
        let frame = renderer
            .render(&view, &world, (w, h), &slate, true)
            .map_err(|e| format!("Probe sky lighting: {e}"))?
            .ok_or("Missing sky lighting readback")?;
        samples.push(frame[center]);
    }
    assert!(samples[0] > samples[1], "Sky blocker failed: {samples:?}");
    assert!(
        samples[2] > samples[1],
        "Direct light lost under occlusion: {samples:?}"
    );
    Ok(())
}

/// Check adjacent clip edges and pointer conversion for fractional and integral densities.
fn dpi() -> Result<(), String> {
    use slate_core::{FSlateLayoutTransform, FSlateWindowElementList, Point, Rect};
    assert!(FSlateLayoutTransform::new(0).is_err());
    for density in [96, 120, 144, 192] {
        let t = FSlateLayoutTransform::new(density)
            .map_err(|e| format!("Layout transform failed: {e}"))?;
        let (w, h) = t.extent(1919, 1079);
        use slate_core::font::{FSlateFontInfo, FSlateFontRenderer};
        let path = "/Game/场景/LevelPrototyping/Meshes/SM_Cylinder8";
        let lines = slate::FSlateTextBlockLayout::wrap(path, 85, t, FSlateFontInfo::NORMAL);
        assert_eq!(lines.concat(), path);
        assert!(lines.len() > 2);
        for line in lines {
            assert!(
                !line.is_empty()
                    && t.measure(line, FSlateFontInfo::NORMAL)
                        .is_some_and(|m| m.0 <= 85)
            );
        }
        assert_eq!(
            slate::FSlateTextBlockLayout::wrap("字W", 0, t, FSlateFontInfo::NORMAL),
            ["字", "W"]
        );
        for label in ["Window", "编辑器", "AV 123.5"] {
            let info = FSlateFontInfo::NORMAL;
            let (width, height, _) = t
                .measure(label, info)
                .ok_or("Missing scaled measurements")?;
            let pixel = FSlateFontRenderer::measure(
                label,
                FSlateFontInfo {
                    dpi: density,
                    ..info
                },
            )
            .ok_or("Missing physical measurements")?;
            for start in 0..4 {
                let rect = t.rect(Rect::new(start, start, start + width, start + height));
                assert!(rect.width() >= pixel.0 && rect.height() >= pixel.1);
            }
        }
        let editor = level_editor::SLevelEditor::new("DPI".into());
        let canvas = editor.paint_scaled(w, h, Point { x: 0, y: 0 }, t);
        let edit = canvas
            .anchor(level_editor::Action::Menu(1))
            .ok_or("Missing Edit menu")?;
        let edge = t.rect(edit).min;
        assert!(canvas.at(t.local(edge)) == Some(level_editor::Action::Menu(1)));
        let mut list = FSlateWindowElementList::new(w, h);
        list.fill(Rect::new(0, 0, 37, h), 0xff0000);
        list.fill(Rect::new(37, 0, w, h), 0x00ff00);
        let physical = t.physical(&mut list, 1919, 1079);
        assert_eq!(list.bounds.width(), w);
        assert_eq!(physical.bounds.width(), 1919);
        let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
        let data = renderer
            .draw(&physical)
            .map_err(|e| format!("Scaled brushes failed: {e}"))?;
        for x in 0..1919 {
            let color = if t.local(Point { x, y: 0 }).x < 37 {
                [0, 0, 255, 255]
            } else {
                [0, 255, 0, 255]
            };
            assert_eq!(
                &data[4 * x as usize..4 * x as usize + 4],
                &color,
                "DPI {density} x={x}"
            );
        }
    }
    Ok(())
}

/// Check representative glyph coverage and advance widths on the native Chinese desktop.
fn cjk() -> Result<(), String> {
    let culture = ue_core::internationalization::FCulture::system()
        .map_err(|e| format!("Visual locale query failed: {e}"))?;
    if !culture.name.starts_with("zh") {
        return Ok(());
    }
    for size in [13, 19, 24] {
        let glyph = |ch| {
            slate_core::font::rasterize(ch, size)
                .map_err(|e| format!("Glyph {ch} at {size} failed: {e}"))
        };
        let first = glyph('\u{6587}').map_err(|e| format!("Initial ideograph failed: {e}"))?;
        let second = glyph('\u{4ef6}').map_err(|e| format!("Second ideograph failed: {e}"))?;
        assert_ne!(first.mask, second.mask);
        for g in [first, second] {
            assert!(g.mask.iter().any(|&v| v != 0));
            assert!(g.advance >= i32::from(size) - 2 && g.advance <= i32::from(size) + 2);
            assert!(g.top > 0 && g.top <= i32::from(size) + 1);
        }
    }
    Ok(())
}

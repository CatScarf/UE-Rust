mod audio;
mod audio_algorithms;
mod audio_dsp;
mod audio_effects;
mod audio_mixer_io;
mod audio_submix;
mod audio_ui;
mod chaos_broadphase;
mod chaos_ccd_character;
mod chaos_cloth_advanced;
mod chaos_cloth_constraints;
mod chaos_cloth_destruction;
mod chaos_clustering;
mod chaos_collision_solver;
mod chaos_deformable;
mod chaos_dynamics;
mod chaos_fracture_softs;
mod chaos_geometry;
mod chaos_implicit_suspension;
mod chaos_joints;
mod chaos_narrowphase;
mod chaos_particles_evolution;
mod chaos_per_particle;
mod chaos_queries_mass;
mod chaos_softs;
mod chaos_sweep;
mod collision;
mod compact_binary;
mod compression;
mod culling;
mod distance_field;
mod enhanced_input;
mod latent;
mod level_world_render_m1_6;
mod light;
mod lumen_mesh_cards;
mod mesh_simplify;
mod movie_scene;
mod paper2d;
mod post_process;
mod reference_skeleton;
mod render_graph;
mod rig_vm;
mod script_array;
mod script_math;

/// Cover native resolution budgets, aspect ratios and layered user preferences.
fn screen_percentage() -> Result<(), String> {
    use ue_core::config::FConfigFile;
    use ue_engine::screen_percentage::FStaticResolutionFractionHeuristic;
    let mut driver = FStaticResolutionFractionHeuristic::default();
    assert_eq!(driver.resolve([1280, 720], 2., false), 1.);
    assert_eq!(driver.resolve([2560, 1440], 2., false), 0.5);
    assert_eq!(driver.resolve([3840, 2160], 1., true), 0.5);
    assert!((driver.resolve([7680, 4320], 1., true) - 1. / 3.).abs() < 1e-6);
    let scale = driver.resolve([1920, 1080], 1., true);
    assert!(scale > 0.5 && scale < 1.);
    assert_eq!(driver.resolve([1080, 1920], 1., true), scale);
    let project=FConfigFile::parse(b"[/Script/UnrealEd.EditorPerformanceProjectSettings]\nNonRealtimeScreenPercentageMode=Manual\nManualScreenPercentage=75\n").map_err(|e|format!("Parse project scale: {e}"))?;
    driver
        .apply_settings(&[project], false)
        .map_err(|e| format!("Load project scale: {e}"))?;
    assert_eq!(driver.resolve([1920, 1080], 2., false), 0.75);
    let user=FConfigFile::parse(b"[/Script/UnrealEd.EditorPerformanceSettings]\nNonRealtimeScreenPercentageMode=ProjectDefault\nManualScreenPercentage=50\nbOverrideManualScreenPercentage=True\n").map_err(|e|format!("Parse user scale: {e}"))?;
    driver
        .apply_settings(&[user], true)
        .map_err(|e| format!("Load user scale: {e}"))?;
    assert_eq!(driver.resolve([1920, 1080], 2., false), 2. / 3.);
    let curve = FConfigFile::parse(b"[Rendering.AutoScreenPercentage]\nMidDisplayResolution=720\n")
        .map_err(|e| format!("Parse invalid curve: {e}"))?;
    assert!(driver.apply_curve(&curve).is_err());
    assert_eq!(driver.resolve([1920, 1080], 1., true), scale);
    Ok(())
}
mod decal;
mod localization;
mod material;
mod material_expressions;
mod material_expressions_m1_6;
mod mesh;
mod niagara_data_interfaces;
mod niagara_simulation;
mod niagara_vm;
use std::time::{Duration, Instant};
use ubt::{Mode, Suite, Target, audit, test_mode};

/// Measure each case independently of process startup.
fn check(name: &str, run: impl FnOnce()) -> Result<(), String> {
    let start = Instant::now();
    run();
    let elapsed = start.elapsed();
    eprintln!("{name}: {elapsed:?}");
    test_mode::budget(name, elapsed, Duration::from_millis(10))
}

/// Keep the grouped command hit grid aligned with its measured brush bounds.
fn toolbar_geometry() {
    use slate::{EToolBarBlock as B, FToolBarStyle, Icon, SCanvas, SMultiBoxWidget};
    use slate_core::font::FSlateFontRenderer as Font;
    use slate_core::{FSlateLayoutTransform, Point, Rect};
    assert_eq!(Font::middle_ellipsis_range(&[], 5), 0..0);
    assert_eq!(Font::middle_ellipsis_range(&[4, 8, 3, 6], 3), 2..3);
    assert_eq!(Font::middle_ellipsis_range(&[4, 8, 3, 6], 11), 1..3);
    assert_eq!(Font::middle_ellipsis_range(&[4, 8, 3, 6], 12), 1..4);
    assert_eq!(Font::middle_ellipsis_range(&[4, 8, 3, 6], 30), 0..4);
    assert_eq!(Font::middle_ellipsis_range(&[4, 8, 3, 6, 4], 25), 0..5);
    use slate_core::layout::FMargin;
    let brush = slate_core::style_set::FSlateVectorImageBrush {
        path: "test.svg",
        size: 16,
        tint: [255; 4],
        box_margin: [0; 4],
        raster_margin: None,
    };
    let source =
        br#"<svg width="16" height="16"><rect width="16" height="16" fill="white"/></svg>"#;
    let Ok(pixels) = brush.rasterize_bytes(source, 24, 24, 0xff9c00) else {
        panic!("Failed to rasterize a scaled vector brush")
    };
    assert_eq!(pixels[12 * 24 + 12], [0, 156, 255, 255]);
    let stretched=br#"<svg width="8" height="8" viewBox="0 0 8 8"><rect x="2" y="2" width="4" height="4" fill="white"/></svg>"#;
    let Ok(rect) = brush.rasterize_bytes(stretched, 12, 20, 0xffffff) else {
        panic!("Failed to fit non-square Slate brush")
    };
    assert_eq!(rect.iter().filter(|p| p[3] == 255).count(), 60);
    let gradient=br##"<svg width="16" height="16"><rect width="16" height="16" fill="url(#test)"/><defs><linearGradient id="test" x1="0%" x2="100%"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs></svg>"##;
    let Ok(colors) = brush.rasterize_bytes(gradient, 16, 16, 0xffffff) else {
        panic!("Failed to resolve a forward SVG gradient")
    };
    assert!(colors[128][2] > colors[143][2]);
    let mut list = slate_core::FSlateWindowElementList::new(80, 40);
    let Some(tab) = slate_core::app_style::FAppStyle::brush("Docking.Tab.Foreground") else {
        panic!("Missing dock style")
    };
    list.elements.push((
        list.clip,
        slate_core::FSlateDrawElement::Brush(Rect::new(1, 1, 61, 26), tab, 0xffffff),
    ));
    let Ok(dpi) = FSlateLayoutTransform::new(144) else {
        panic!("Invalid tab DPI")
    };
    let scaled = dpi.physical(&mut list, 120, 60);
    let slate_core::FSlateDrawElement::Brush(_, image, _) = &scaled.elements[0].1 else {
        panic!("Missing physical tab")
    };
    assert_eq!(image.box_margin, [4; 4]);
    assert_eq!(image.raster_margin, Some([6; 4]));
    let combo = slate::SComboButton::simple_icon("Icons.Filter", true, FMargin::symmetric(1, 0));
    assert_eq!(combo.slot().compute_desired_size(), Point { x: 42, y: 22 });
    let icon_only = slate::SComboButton::simple_icon("Icons.Settings", false, FMargin::default());
    assert_eq!(
        icon_only.slot().compute_desired_size(),
        Point { x: 20, y: 18 }
    );
    let major = slate::SDockingTabStack::<level_editor::Panel>::MAJOR_DESIRED_HEIGHT;
    for dpi in [96, 120, 144, 168, 192] {
        let Ok(base) = FSlateLayoutTransform::new(dpi) else {
            panic!("Invalid desktop DPI")
        };
        let scaled = base.after_auto_height(Rect::new(0, 28, 640, 59), major, 681);
        let toolbar = scaled.rect(Rect::new(0, 59, 640, 99));
        assert_eq!(
            toolbar.min.y,
            ((28. + major) * scaled.scale()).round() as i32
        );
        assert_eq!(scaled.local(toolbar.min).y, 59);
        assert_eq!(
            scaled
                .local(Point {
                    x: 0,
                    y: toolbar.min.y - 1
                })
                .y,
            58
        );
        assert_eq!(scaled.rect(Rect::new(0, 99, 640, 681)).min.y, toolbar.max.y);
        assert_eq!(
            scaled.rect(Rect::new(0, 681, 640, 720)),
            base.rect(Rect::new(0, 681, 640, 720))
        );
    }
    let Ok(transform) = FSlateLayoutTransform::new(144) else {
        panic!("Invalid fractional monitor scale")
    };
    let mut list = slate_core::FSlateWindowElementList::new(100, 30);
    let info = slate_core::font::FSlateFontInfo::NORMAL;
    list.set_clip(Rect::new(0, 0, 75, 30));
    list.clipped_label(Rect::new(51, 0, 90, 20), 12, "Actor", info, 0xffffff);
    list.set_clip(list.bounds);
    list.position_elements(0, [-1. / 3., 0.]);
    list.fill(Rect::new(0, 2, 16, 20), 0xffffff);
    list.arrange_vertical(1, 2. / 3., 0.);
    let output = transform.physical(&mut list, 150, 45);
    let slate_core::FSlateDrawElement::Font(p, _, font, _) = &output.elements[0].1 else {
        panic!("Missing fractional text run")
    };
    assert_eq!(p.x, 76);
    assert_eq!(output.elements[0].0, Rect::new(76, 0, 113, 30));
    let slate_core::FSlateDrawElement::Box(rect, _) = &output.elements[1].1 else {
        panic!("Missing fractional overlay")
    };
    assert_eq!(*rect, Rect::new(0, 4, 24, 30));
    assert_eq!(font.pixels(), 20);
    let view = Rect::new(0, 0, 100, 20);
    list.viewport(view);
    list.set_clip(view);
    list.fill(view, 0xffffff);
    list.align_clip_bottom(1, 20, 0.5);
    let mut overlay = slate_core::FSlateWindowElementList::new(100, 30);
    overlay.fill(view, 0);
    overlay.arrange_vertical(0, 0., 0.5);
    if let Err(e) = list.viewport_layer(view, overlay) {
        panic!("Insert fractional overlay: {e}");
    }
    let layered = transform.physical(&mut list, 150, 45);
    let slate_core::FSlateDrawElement::Box(rect, _) = &layered.elements[1].1 else {
        panic!("Missing game layer")
    };
    assert_eq!(rect.max.y, 31);
    assert_eq!(layered.elements[2].0.max.y, rect.max.y);
    let status = FToolBarStyle::STATUS_BAR;
    assert_eq!(status.row_height(), 32);
    let separator = status.section_separator();
    assert_eq!(separator.compute_desired_size().x, 10);
    assert_eq!(
        separator.arrange(Rect::new(0, 4, 10, 28)),
        Rect::new(4, -1, 6, 33)
    );
    let mut bar = SMultiBoxWidget::new(FToolBarStyle::SLIM, FSlateLayoutTransform::IDENTITY);
    let mut viewport =
        SMultiBoxWidget::new(FToolBarStyle::VIEWPORT, FSlateLayoutTransform::IDENTITY);
    viewport.button(Some(Icon::Move), "", Some(1), false, false);
    viewport.raised_children_space(true);
    viewport.button(Some(Icon::Magnet), "", Some(2), true, false);
    viewport.raised_children_space(false);
    let commands = 8 + 24 + 46;
    assert_eq!(viewport.compute_desired_size().x, commands + 20 + 16);
    assert!(viewport.clip_horizontal(commands + 20, 3, |_| 0).is_empty());
    assert_eq!(viewport.compute_desired_size().x, commands + 20);
    assert!(viewport.clip_horizontal(commands, 3, |_| 0).is_empty());
    assert_eq!(viewport.compute_desired_size().x, commands);
    assert_eq!(
        viewport.clip_horizontal(commands - 1, 3, |_| 0),
        [(2, false)]
    );
    let mut split = SMultiBoxWidget::new(FToolBarStyle::VIEWPORT, FSlateLayoutTransform::IDENTITY);
    split.raised_split(Icon::AlignGrid(false), "", 1, 2, true);
    let size = split.compute_desired_size();
    assert_eq!(size.x, 8 + 2 + 24 + 14 + 4);
    let mut ui = SCanvas::new(size.x, size.y, Point { x: 0, y: 0 });
    split.paint(&mut ui, Rect::new(0, 0, size.x, size.y));
    assert_eq!(ui.at(Point { x: 29, y: 12 }), Some(1));
    assert_eq!(ui.at(Point { x: 30, y: 12 }), Some(2));
    assert_eq!(
        split.clip_horizontal(size.x - 1, 3, |_| 0),
        [(1, true), (2, true)]
    );
    let mut labeled =
        SMultiBoxWidget::new(FToolBarStyle::VIEWPORT, FSlateLayoutTransform::IDENTITY);
    labeled.raised_split(Icon::SnapLocation, "10", 1, 2, true);
    let advance = FSlateLayoutTransform::IDENTITY
        .measure("10", slate_core::font::FSlateFontInfo::NORMAL)
        .map_or(0, |m| m.0);
    let width = 8 + 2 + 24 + 4 + advance + 2 + 6 + 4 + 4;
    assert_eq!(labeled.compute_desired_size().x, width);
    let mut split_hit = SCanvas::new(width, 32, Point { x: 0, y: 0 });
    labeled.paint(&mut split_hit, Rect::new(0, 0, width, 32));
    assert_eq!(
        split_hit.anchor(2).map(|r| r.width()),
        Some(4 + advance + 2 + 6 + 4)
    );
    let mut combos = SMultiBoxWidget::new(FToolBarStyle::SLIM, FSlateLayoutTransform::IDENTITY);
    combos.button(Some(Icon::Blueprint), "", Some(1), true, false);
    assert_eq!(combos.compute_desired_size().x, 8 + 16 + 20 + 1 + 16 + 2);
    combos.styled_button(B::Mode, Some(Icon::SelectMode), "", Some(2), true, false);
    assert_eq!(
        combos.compute_desired_size().x,
        8 + 55 + 20 + 16 + 16 + 2 + 16 + 2
    );
    let mut options = SMultiBoxWidget::new(FToolBarStyle::SLIM, FSlateLayoutTransform::IDENTITY);
    options.styled_button(
        B::WithOptions,
        Some(Icon::QuickRender),
        "",
        Some(3),
        false,
        false,
    );
    options.styled_button(B::Settings, Some(Icon::More), "", Some(4), false, false);
    assert_eq!(options.compute_desired_size().x, 8 + 36 + 16);
    let origin = combos.compute_desired_size().x;
    let groups = [combos, options];
    let mut grouped = SCanvas::new(400, 40, Point { x: 0, y: 0 });
    SMultiBoxWidget::paint_groups(&mut grouped, Rect::new(0, 0, 400, 40), &groups);
    assert_eq!(grouped.anchor(3).map(|r| r.min.x), Some(origin + 4));
    assert_eq!(grouped.anchor(4).map(|r| r.min.x), Some(origin + 4 + 36));
    bar.styled_button(B::Start, Some(Icon::Play), "", Some(1), false, false);
    bar.styled_button(B::Middle, Some(Icon::Stop), "", None, false, false);
    bar.styled_button(B::EndSettings, Some(Icon::More), "", Some(2), false, false);
    let size = bar.compute_desired_size();
    assert_eq!((size.x, size.y), (8 + 10 + 34 + 28 + 1 + 22 + 8, 40));
    let point = |x| Point { x, y: size.y / 2 };
    let render = |width| {
        let mut ui = SCanvas::new(width, size.y, point(0));
        bar.paint(&mut ui, Rect::new(0, 0, width, size.y));
        ui
    };
    let full = render(size.x);
    assert_eq!(full.at(point(13)), None);
    assert_eq!(full.at(point(14)), Some(1));
    assert_eq!(full.at(point(47)), Some(1));
    assert_eq!(full.at(point(48)), None);
    assert_eq!(full.at(point(76)), None);
    assert_eq!(full.at(point(77)), Some(2));
    assert_eq!(full.at(point(99)), None);
    assert_eq!(render(102).at(point(77)), None);
}

/// Check the fixed-position splitter when a neighboring child reaches minimum size.
fn stacked_geometry() {
    use slate::{EOrientation, SSplitter};
    use slate_core::Rect;
    assert_eq!(SSplitter::resize_share(100, 0), Some(0.2));
    let rect = Rect::new(10, 20, 320, 200);
    let (cells, handles) = SSplitter::arrange_three(rect, EOrientation::Horizontal, [0.25, 0.75]);
    assert_eq!(cells.map(|r| r.width()), [75, 150, 75]);
    let (resized, after) = SSplitter::arrange_three(
        rect,
        EOrientation::Horizontal,
        SSplitter::resize_three(rect.width(), [0.25, 0.75], 0, i32::MAX),
    );
    assert_eq!(resized[1].width(), 20);
    assert_eq!(handles[1], after[1]);
    let moved = SSplitter::resize_three(rect.width(), [0.25, 0.75], 1, i32::MIN);
    let (cells, after) = SSplitter::arrange_three(rect, EOrientation::Horizontal, moved);
    assert_eq!(cells[1].width(), 20);
    assert_eq!(handles[0], after[0]);
    for height in 0..75 {
        let (cells, handles) = SSplitter::arrange_three(
            Rect::new(0, 0, 100, height),
            EOrientation::Vertical,
            [0., 1.],
        );
        let mut y = 0;
        for r in [cells[0], handles[0], cells[1], handles[1], cells[2]] {
            assert_eq!(r.min.y, y);
            assert!(r.height() >= 0);
            y = r.max.y;
        }
        assert_eq!(y, height);
    }
}

/// Exercise CLI validation, source policy and exact timing boundaries.
pub fn run() -> Result<(), String> {
    render_graph::run().map_err(|e| format!("Render graph: {e}"))?;
    distance_field::run().map_err(|e| format!("Mesh distance field: {e}"))?;
    mesh_simplify::run().map_err(|e| format!("Mesh simplification: {e}"))?;
    lumen_mesh_cards::run().map_err(|e| format!("Lumen cards: {e}"))?;
    audio::run().map_err(|e| format!("Audio playback: {e}"))?;
    audio_algorithms::run().map_err(|e| format!("Audio algorithms: {e}"))?;
    audio_dsp::run().map_err(|e| format!("Audio DSP: {e}"))?;
    audio_submix::run().map_err(|e| format!("Audio submix: {e}"))?;
    audio_mixer_io::run().map_err(|e| format!("Audio mixer I/O: {e}"))?;
    audio_effects::run().map_err(|e| format!("Audio effects: {e}"))?;
    niagara_vm::run().map_err(|e| format!("Niagara VM: {e}"))?;
    niagara_data_interfaces::run().map_err(|e| format!("Niagara data interfaces: {e}"))?;
    niagara_simulation::run().map_err(|e| format!("Niagara simulation: {e}"))?;
    rig_vm::run().map_err(|e| format!("RigVM flow: {e}"))?;
    chaos_sweep::run().map_err(|e| format!("Character collision: {e}"))?;
    chaos_broadphase::run().map_err(|e| format!("Chaos broadphase: {e}"))?;
    chaos_dynamics::run().map_err(|e| format!("Chaos dynamics: {e}"))?;
    chaos_joints::run().map_err(|e| format!("Chaos joints: {e}"))?;
    chaos_cloth_destruction::run().map_err(|e| format!("Chaos cloth and destruction: {e}"))?;
    chaos_ccd_character::run().map_err(|e| format!("Chaos CCD and character: {e}"))?;
    chaos_clustering::run().map_err(|e| format!("Chaos clustering: {e}"))?;
    chaos_cloth_advanced::run().map_err(|e| format!("Chaos advanced cloth: {e}"))?;
    chaos_implicit_suspension::run()
        .map_err(|e| format!("Chaos implicit shapes and suspension: {e}"))?;
    chaos_collision_solver::run().map_err(|e| format!("Chaos collision solver: {e}"))?;
    chaos_softs::run().map_err(|e| format!("Chaos softs: {e}"))?;
    chaos_queries_mass::run().map_err(|e| format!("Chaos queries and mass: {e}"))?;
    chaos_cloth_constraints::run().map_err(|e| format!("Chaos cloth constraints: {e}"))?;
    chaos_deformable::run().map_err(|e| format!("Chaos deformable: {e}"))?;
    chaos_particles_evolution::run().map_err(|e| format!("Chaos particles and evolution: {e}"))?;
    chaos_narrowphase::run().map_err(|e| format!("Chaos narrowphase: {e}"))?;
    chaos_fracture_softs::run().map_err(|e| format!("Chaos fracture softs: {e}"))?;
    chaos_per_particle::run().map_err(|e| format!("Chaos per particle: {e}"))?;
    chaos_geometry::run().map_err(|e| format!("Chaos geometry: {e}"))?;
    script_math::run().map_err(|e| format!("Blueprint transform checks: {e}"))?;
    reference_skeleton::run().map_err(|e| format!("Reference hierarchy: {e}"))?;
    movie_scene::run().map_err(|e| format!("MovieScene: {e}"))?;
    latent::run().map_err(|e| format!("Latent actions: {e}"))?;
    enhanced_input::run().map_err(|e| format!("Enhanced input: {e}"))?;
    let mut paper_result = Ok(());
    check("paper2d", || paper_result = paper2d::run())
        .map_err(|e| format!("Paper2D bench: {e}"))?;
    paper_result.map_err(|e| format!("Paper2D checks failed: {e}"))?;
    let mut audio_ui_result = Ok(());
    check("audio_ui", || audio_ui_result = audio_ui::run())
        .map_err(|e| format!("Audio/UI bench: {e}"))?;
    audio_ui_result.map_err(|e| format!("Audio/UI checks failed: {e}"))?;
    let parse = |args: &str| {
        Mode::parse(
            &args
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    };
    check("stacked splitter", stacked_geometry).map_err(|e| format!("Stacked splitter: {e}"))?;
    check("clipboard editing", || {
        let mut input = slate::SSearchBox::default();
        input.focused = true;
        input.set_text("A中🙂B");
        input.key(37);
        input.edit_key(37, true);
        input.edit_key(37, true);
        assert_eq!(input.selected_text(), Some("中🙂"));
        assert!(!input.paste("\r\n"));
        assert_eq!(input.selected_text(), Some("中🙂"));
        assert!(input.paste("测\r\n试"));
        assert_eq!(input.text(), "A测试B");
        assert!(input.restore_edit(false));
        assert_eq!(input.selected_text(), Some("中🙂"));
        assert!(input.restore_edit(true));
        assert_eq!(input.text(), "A测试B");
    })
    .map_err(|e| format!("Clipboard editing failed: {e}"))?;
    check("local text history", || {
        let mut input = slate::SSearchBox::default();
        input.focused = true;
        input.set_text("A文B");
        input.key(37);
        input.edit_key(37, true);
        assert!(input.insert('字'));
        assert!(input.restore_edit(false));
        assert_eq!(input.text(), "A文B");
        assert!(input.restore_edit(true));
        assert_eq!(input.text(), "A字B");
        assert!(input.restore_edit(false));
        assert!(input.key(46));
        assert_eq!(input.text(), "AB");
        assert!(!input.restore_edit(true));
        assert!(input.restore_edit(false));
        input.commit();
        input.focused = true;
        assert!(!input.restore_edit(false));
        input.clear();
        for _ in 0..105 {
            assert!(input.insert('界'));
        }
        for _ in 0..99 {
            assert!(input.restore_edit(false));
        }
        assert!(!input.restore_edit(false));
        assert_eq!(input.text(), "界".repeat(6));
    })
    .map_err(|e| format!("Local text history failed: {e}"))?;
    check("text selection", || {
        let mut field = slate::SSearchBox::default();
        field.focused = true;
        field.set_text("A中🙂B");
        field.key(37);
        field.edit_key(37, true);
        field.edit_key(37, true);
        assert!(field.insert('文'));
        assert_eq!(field.text(), "A文B");
        field.edit_key(36, true);
        assert!(field.key(46));
        assert_eq!(field.text(), "B");
        field.edit_key(35, true);
        field.edit_key(37, true);
        assert!(!field.key(8));
        assert_eq!(field.text(), "B");
        field.select_all();
        assert!(field.key(8));
        assert!(field.text().is_empty());
        field.set_text("test");
        field.select_all();
        field.set_text("字");
        assert!(field.insert('!'));
        assert_eq!(field.text(), "字!");
    })
    .map_err(|e| format!("Text selection failed: {e}"))?;
    check("toolbar geometry", toolbar_geometry)
        .map_err(|e| format!("Toolbar layout failed: {e}"))?;
    check("natural comparison", || {
        use ue_core::comparison_utility::compare_natural_order as compare;
        assert!(compare("Cube_2", "cube10").is_lt());
        assert!(compare("H10_Part_012", "h10Part9").is_gt());
        assert!(compare("Box_09", "BOX_9").is_gt());
        assert!(compare("Box", "bOx").is_eq());
        assert!(compare("山2", "山10").is_lt());
        assert!(compare("x9223372036854775808", "x0").is_lt());
        assert!(compare("x18446744073709551616", "x1").is_lt());
        assert!(compare("A_B", "AB").is_gt());
    })
    .map_err(|e| format!("Object label sorting failed: {e}"))?;
    check("game default map",||{
        let Ok(ini)=ue_core::config::FConfigFile::parse(b"[/Script/EngineSettings.GameMapsSettings]\nEditorStartupMap=/Game/Test\nGameDefaultMap=/Game/Play.Play\n")else{panic!("Invalid map configuration");};
        assert_eq!(ini.game_default_map(),Some("/Game/Play"));
        assert_eq!(ini.startup_map(),Some("/Game/Test"));
        assert_eq!(parse("launch runtime"),Ok(Mode::Launch{target:Target::Runtime,release:true,args:vec![]}));
    }).map_err(|e|format!("Runtime dispatch failed: {e}"))?;
    check("Blueprint query", || {
        assert_eq!(
            parse("inspect Player.uasset --blueprint"),
            Ok(Mode::Inspect(vec![
                "Player.uasset".into(),
                "--blueprint".into()
            ]))
        );
    })
    .map_err(|e| format!("Blueprint inspection dispatch: {e}"))?;
    check("shader mount", || {
        let mount = std::path::Path::new("Shaders");
        let path = |name| shader_compiler_common::mounted(mount, name);
        let source = b"half scale(in half v){return v;} float scale(float v){return v;} uint pack(in float3 v){return asuint(v.x);} uint3 mask(int3 v,bool enabled=true){return enabled?v:0;} struct FPair {float2 xy;}; FPair makePair(float2 p){FPair a; a.xy=p; return a;}";
        let Ok(definitions) = shader_compiler_common::minifier::FShaderDefinitions::parse(source)
        else {
            panic!("Shader overload parse failed")
        };
        let mut linked = Vec::new();
        assert!(
            definitions
                .append(&mut linked, &[("scale", &["half"])])
                .is_ok()
        );
        assert_eq!(linked, b"\nhalf scale(in half v){return v;}");
        linked.clear();
        assert!(definitions.append(&mut linked,&[("pack",&["float3"])]).is_ok());
        assert_eq!(linked,b"\nuint pack(in float3 v){return asuint(v.x);}");
        linked.clear();
        assert!(definitions.append(&mut linked,&[("mask",&["int3","bool"])]).is_ok());
        assert!(linked.starts_with(b"\nuint3 mask("));
        assert!(definitions.conditional("makePair",&["float2"]).is_ok_and(|body|body.starts_with(b"FPair makePair(")));
        assert_eq!(
            path("/Engine/Public/Platform.ush"),
            Ok(mount.join("Public/Platform.ush"))
        );
        for name in [
            "/Engine/../Private/Test.usf",
            "/Engine/X/.. /Test.ush",
            "/Engine/A//B",
            "/Engine/C:/X",
            "/Engine/X\\Y",
            "/Engine/./X",
            "/Other/X",
            "/Engine/A\nB",
        ] {
            assert!(path(name).is_err(), "{name}");
        }
    })
    .map_err(|e| format!("Shader mount validation failed: {e}"))?;
    check("mounted radiance permutations", || {
        use shader_compiler_common::minifier::bind_runtime_permutation;
        let source = "// #if GATHER\r\n#if GATHER\r\n#ifdef SKY\nread();\n#else\nstore();\n#endif\n#endif\nfinish();";
        assert_eq!(
            bind_runtime_permutation(source,"GATHER","enabled()").as_deref(),
            Ok("// #if GATHER\r\nif (enabled()) {\r\n#ifdef SKY\nread();\n#else\nstore();\n#endif\n}\nfinish();")
        );
        for invalid in [
            "#if GATHER && SKY\n#endif",
            "#if GATHER\n#else\n#endif",
            "#if GATHER\n#if SKY\n#endif",
            "#if GATHER\n#endif\n#if GATHER\n#endif",
        ] {
            assert!(bind_runtime_permutation(invalid,"GATHER","enabled()").is_err());
        }
    })
    .map_err(|e| format!("Bind mounted filter permutation: {e}"))?;
    check("shader cache", || {
        let mut input = shader_compiler_common::FShaderCompilerInput::default();
        input.append(b"VS");
        input.append(b"60");
        let original = input.signature(b"DXIL");
        assert_ne!(original, input.signature(b"DXI!"));
        let mut other = shader_compiler_common::FShaderCompilerInput::default();
        other.append(b"VS6");
        other.append(b"0");
        assert_ne!(original, other.signature(b"DXIL"));
        input.append(b"include");
        assert_ne!(original, input.signature(b"DXIL"));
    })
    .map_err(|e| format!("Shader cache validation failed: {e}"))?;
    check("build", || {
        assert_eq!(
            parse("build"),
            Ok(Mode::Build {
                target: Target::All,
                release: true
            })
        );
        assert_eq!(
            parse("build --debug --target editor"),
            Ok(Mode::Build {
                target: Target::Editor,
                release: false
            })
        );
        assert!(parse("build --debug --release").is_err());
        assert!(parse("build --debug --debug").is_err());
        assert_eq!(
            parse("build --target runtime --release"),
            Ok(Mode::Build {
                target: Target::Runtime,
                release: true
            })
        );
        assert!(parse("build --target").is_err());
        assert!(parse("build --release --release").is_err());
    })
    .map_err(|e| format!("Build options: {e}"))?;
    check("dispatch", || {
        assert_eq!(parse("test"), Ok(Mode::Test(Suite::Fast)));
        assert!(parse("test --unit --visual").is_err());
        assert!(parse("launch all").is_err());
        assert_eq!(
            parse("launch editor -- --release"),
            Ok(Mode::Launch {
                target: Target::Editor,
                release: true,
                args: vec!["--release".into()]
            })
        );
        assert_eq!(
            parse("launch runtime --debug -- --dx12"),
            Ok(Mode::Launch {
                target: Target::Runtime,
                release: false,
                args: vec!["--dx12".into()]
            })
        );
        assert!(parse("launch runtime --debug --release").is_err());
        assert_eq!(
            parse("launch editor --release"),
            Ok(Mode::Launch {
                target: Target::Editor,
                release: true,
                args: vec![]
            })
        );
    })
    .map_err(|e| format!("Command routing: {e}"))?;
    check("audit",||{
        let eqs = std::path::Path::new("Engine/Source/Runtime/AIModule/Private/EnvironmentQuery/Tests");
        assert!(audit::is_environment_query_source(&eqs.join("EnvQueryTest_Distance.rs")));
        assert!(!audit::is_environment_query_source(&eqs.join("smoke.rs")));
        assert!(!audit::is_environment_query_source(std::path::Path::new("Engine/Tests/EnvQueryTest_Distance.rs")));
        assert!(audit::source("#[cfg(test)]",true).is_err());
        assert!(audit::source("#[test]",true).is_err());
        assert!(audit::source("#[test]",false).is_ok());
        assert!(audit::source("unsafe { operation() }",false).is_err());
        assert!(audit::source("let value = unsafe { operation() };",false).is_err());
        assert!(audit::source("#[allow(unsafe_code)]\n// SAFETY: Live handle.\nlet value =\nunsafe { operation() };",false).is_ok());
    }).map_err(|e| format!("Source policy: {e}"))?;
    check("rectangles", || {
        use ue_core::{FIntPoint, FIntRect};
        let mut rect = FIntRect::new(-10, 0, 20, 30);
        assert!(rect.contains(FIntPoint { x: -10, y: 0 }));
        assert!(!rect.contains(FIntPoint { x: 20, y: 15 }));
        rect.clip(FIntRect::new(25, 5, 50, 80));
        assert_eq!((rect.width(), rect.height()), (0, 25));
    })
    .map_err(|e| format!("Rectangle checks: {e}"))?;
    check("archive", || {
        use ue_core::archive::FArchive;
        let input = [254, 255, 255, 255, 0x2d, 0x4e, 0, 0, 2, 0, 0, 0, b'A', 0];
        let mut ar = FArchive::new(&input);
        assert_eq!(ar.string(), Ok("中".into()));
        assert_eq!(ar.string(), Ok("A".into()));
        assert!(ar.take(usize::MAX).is_err());
        assert!(ar.seek(input.len() + 1).is_err());
        assert!(FArchive::new(&[2, 0, 0, 0, 1, 2]).string().is_err());
        assert!(FArchive::new(&i32::MIN.to_le_bytes()).string().is_err());
    })
    .map_err(|e| format!("Archive bounds: {e}"))?;
    check("Blueprint arrays", script_array::execute).map_err(|e| format!("Array graph: {e}"))?;
    check("Blueprint bytecode", || {
        let Ok(pkg) = core_uobject::package::FPackage::read(&empty_package()) else {
            panic!("Invalid package fixture")
        };
        let mut f = core_uobject::UFunction {
            name: "Branch".into(),
            owner: 0,
            super_function: 0,
            children: Vec::new(),
            properties: Vec::new(),
            script: &[0x07, 6, 0, 0, 0, 0x27, 0x04, 0x20, 0, 0, 0, 0, 0x53],
            bytecode_size: 17,
            flags: 0,
            event_graph_function: 0,
            event_graph_offset: 0,
        };
        let Ok(code) = f.bytecode(&pkg) else {
            panic!("Missing script")
        };
        assert_eq!(code.statement(16).map(|e| e.storage.start), Some(12));
        let Ok(mut frame) = core_uobject::frame::FFrame::new(&pkg, &f, &[]) else {
            panic!("Missing frame")
        };
        let mut pawn = ue_engine::pawn::APawn::default();
        assert_eq!(
            frame.execute(&code, &mut pawn),
            Ok(core_uobject::frame::Value::Object(0))
        );
        let mut character = ue_engine::character::ACharacter::default();
        character.jump();
        assert!(character.pressed_jump);
        character.stop_jumping();
        assert!(!character.pressed_jump);
        f.script = &[0x06, 2, 0, 0, 0, 0x53];
        f.bytecode_size = 6;
        assert!(f.bytecode(&pkg).is_err());
    })
    .map_err(|e| format!("Script offsets: {e}"))?;
    check("package access and hash", package_access).map_err(|e| format!("Package checks: {e}"))?;
    check("descriptor", || {
        use ue_projects::FProjectDescriptor;
        let raw = b"\xef\xbb\xbf{\"FileVersion\":3,\"Plugins\":[],\"Custom\":{\"v\":123}}";
        let Ok(mut descriptor) = FProjectDescriptor::parse(raw) else {
            panic!("Valid descriptor rejected");
        };
        assert!(!descriptor.editor_plugin_enabled("MovieRenderPipeline",false));
        let Ok(plugins)=FProjectDescriptor::parse(br#"{"FileVersion":3,"Plugins":[{"Name":"MovieRenderPipeline","Enabled":true},{"Name":"Server","Enabled":true,"TargetDenyList":["Editor"]}]}"#)else{panic!("Plugin descriptor failed")};
        assert!(plugins.editor_plugin_enabled("MovieRenderPipeline",false));
        assert!(!plugins.editor_plugin_enabled("Server",true));
        descriptor.set_description("Line\nTwo".into());
        let Ok(bytes) = descriptor.encode() else {
            panic!("Descriptor encoding failed");
        };
        assert_eq!(FProjectDescriptor::parse(&bytes), Ok(descriptor));
        assert!(FProjectDescriptor::parse(br#"{"FileVersion":3,"Plugins":0}"#).is_err());
        assert!(parse("inspect a.uasset --material").is_ok());
        assert!(parse("inspect a.uasset --material other").is_err());
        assert!(parse("inspect a.umap --save-as b.umap --access other").is_err());
        assert!(parse("inspect a.ini --save-as b.ini --startup-map /Game/Map").is_ok());
    })
    .map_err(|e| format!("Descriptor checks: {e}"))?;
    check("config operations",||{
        use ue_core::config::FConfigFile;
        let raw=b"\xef\xbb\xbf[S]\r\n+K=A\r\n+K=A\r\n.K=A\r\n-K=A\r\n+K=B\r\n!X=ClearArray\r\nValue=old\r\n";
        let Ok(mut cfg)=FConfigFile::parse(raw) else{panic!("Valid config rejected");};
        assert_eq!(cfg.values("S","k"),["A","B"]);
        assert!(cfg.values("S","X").is_empty());
        assert!(cfg.replace_scalar("S","Value","new").is_ok());
        assert_eq!(cfg.values("S","Value"),["new"]);
        assert!(cfg.replace_scalar("S","Value","bad\nkey").is_err());
        assert!(cfg.replace_scalar("S","Value","old").is_ok());
        assert_eq!(Ok(cfg),FConfigFile::parse(raw));
        let mut settings = FConfigFile::default();
        assert_eq!(settings.get_bool("S","Lock"),None);
        assert!(settings.set_bool("S","Lock",true).is_ok());
        assert!(settings.set_bool("Other","Enabled",true).is_ok());
        assert!(settings.set_bool("S","Lock",false).is_ok());
        assert!(settings.set_bool("S","New",true).is_ok());
        assert_eq!(settings.get_bool("S","Lock"),Some(false));
        assert_eq!(Ok(settings), FConfigFile::parse(b"[S]\r\nLock=False\r\nNew=True\r\n[Other]\r\nEnabled=True\r\n"));
        let Ok(mut layer) = FConfigFile::parse(b"\xef\xbb\xbf[S]\n;Note\nK=Yes") else {panic!("Layer parse failed")};
        let Ok(mut array)=FConfigFile::parse(b"[S]\nA=a\n; retained\nA=b\n[Other]\nA=b\n") else {panic!("Array parse failed")};
        assert!(array.update_array_entry("S","A",Some("b"),"c").is_ok());
        assert!(array.update_array_entry("S","A",Some("b"),"d").is_err());
        assert!(array.update_array_entry("S","A",None,"bad\nentry").is_err());
        assert!(array.update_array_entry("S","A",None,"d").is_ok());
        assert_eq!(array.repeated("S","A"),["a","c","d"]);
        assert_eq!(Ok(array),FConfigFile::parse(b"[S]\nA=a\n; retained\nA=c\n+A=d\n[Other]\nA=b\n"));
        assert_eq!(layer.get_bool("S","K"),Some(true));
        assert!(layer.set_bool("S","Flag",true).is_ok());
        assert!(layer.set_bool("S","Bad\nKey",true).is_err());
        assert_eq!(Ok(layer),FConfigFile::parse(b"\xef\xbb\xbf[S]\n;Note\nK=Yes\nFlag=True\n"));
    }).map_err(|e|format!("Configuration checks: {e}"))?;
    check("editor arithmetic", || {
        use ue_core::basic_math::FBasicMathExpressionEvaluator as Math;
        for (input, value) in [
            ("-3 + .125 * 4", -2.5),
            ("2^3^2", 512.),
            ("10-3-2", 5.),
            ("42 / 3 / 2", 7.),
            ("sqrt(81) + 13%5", 12.),
            ("+= (2 + 4) / 3", 10.),
            ("*= 2 + 3", 19.),
            ("-= 4^2", -8.),
            ("/= -2", -4.),
            ("1e-3*1000", 1.),
            ("3*-2", -6.),
        ] {
            assert_eq!(Math::evaluate(input, 8.), Ok(value), "{input}");
        }
        for bad in [
            "",
            ")1",
            "2/0",
            "1%0",
            "sqrt(-1)",
            "2*/2",
            "1e+",
            "3 8",
            "+=2)",
            "π",
            &"(".repeat(100),
        ] {
            assert!(Math::evaluate(bad, 8.).is_err(), "{bad}");
        }
        let mut input = slate::SSpinBox::default();
        input.enter(48.);
        input.input.set_text("12.375...");
        assert_eq!(input.number(), Some(12.375));
    })
    .map_err(|e| format!("Numeric entry expressions: {e}"))?;
    check("Slate layout", || {
        use slate_core::Rect;
        use slate_core::layout::{Align, FMargin, SHorizontalBox, SVerticalBox, Slot};
        let mut child = Slot::auto(20, 16);
        child.padding = FMargin::symmetric(2, 1);
        child.vertical = Align::Center;
        let slots = [child, Slot::fill(1), Slot::fill(2)];
        let bounds = Rect::new(0, 0, 125, 42);
        let mut glass = Slot::auto(14, 14);
        glass.horizontal = Align::Center;
        glass.padding.left = 4;
        assert_eq!(glass.arrange(Rect::new(0, 0, 18, 20)).min.x, 6);
        let layers = [child, Slot::auto(40, 4)];
        let overlay = slate_core::SOverlay::compute_desired_size(&layers);
        assert_eq!((overlay.x, overlay.y), (40, 18));
        let arranged = slate_core::SOverlay::on_arrange_children(bounds, layers);
        assert_eq!(arranged[0], Rect::new(2, 13, 123, 29));
        assert_eq!(arranged[1], bounds);
        let size = SHorizontalBox::compute_desired_size(&slots);
        assert_eq!((size.x, size.y), (24, 18));
        let rows = SHorizontalBox::on_arrange_children(bounds, &slots);
        assert_eq!(rows[0], Rect::new(2, 13, 22, 29));
        assert_eq!(rows[1], Rect::new(24, 0, 58, 42));
        assert_eq!(rows[2], Rect::new(58, 0, 125, 42));
        let line = SHorizontalBox::arrange_horizontal(
            bounds,
            &[child, Slot::fill(1), child],
            &[-0.25, 0., -0.25],
        );
        assert_eq!((line[0].trailing, line[1].leading), (-0.25, -0.25));
        assert_eq!((line[1].trailing, line[2].leading), (0.25, 0.25));
        assert_eq!(line[2].rect.max.x, bounds.max.x - 2);
        let column = SVerticalBox::on_arrange_children(bounds, &slots);
        assert_eq!(column[1], Rect::new(0, 18, 125, 26));
        assert_eq!(column[2], Rect::new(0, 26, 125, 42));
        let small = SHorizontalBox::on_arrange_children(Rect::new(0, 0, 20, 12), &slots);
        assert_eq!(small[1].width(), 0);
        assert_eq!(small[2].width(), 0);
        let weighted = [
            Slot::fill_content(100, 100, 1., 1.),
            Slot::fill_content(200, 200, 0., 0.01),
        ];
        let row =
            |width| SHorizontalBox::on_arrange_children(Rect::new(0, 0, width, 24), &weighted);
        assert_eq!(row(450)[0].width(), 250);
        assert_eq!(row(249)[0].width(), 50);
        assert_eq!(row(249)[1].width(), 199);
        assert_eq!(row(75)[0].width(), 0);
        assert_eq!(row(75)[1].width(), 75);
        let limits = [
            Slot::fill_content(0, 20, 1., 1.).constrained(10, 30),
            Slot::fill_content(0, 20, 1., 1.),
        ];
        let grown = SVerticalBox::on_arrange_children(Rect::new(0, 0, 20, 90), &limits);
        assert_eq!(grown[0].height(), 30);
        assert_eq!(grown[1].height(), 60);
        let shrunk = SVerticalBox::on_arrange_children(Rect::new(0, 0, 20, 12), &limits);
        assert_eq!(shrunk[0].height(), 10);
        assert_eq!(shrunk[1].height(), 2);
    })
    .map_err(|e| format!("Slot layout: {e}"))?;
    check("registry dependency boundary", registry).map_err(|e| format!("Registry reader: {e}"))?;
    check("game package mount", || {
        use asset_registry::FAssetRegistry;
        use core_uobject::package_name::FPackageName;
        use std::path::Path;
        let root = Path::new("Content");
        let file = Path::new("Engine/Content/Materials/M_Base.uasset");
        assert_eq!(
            FPackageName::legacy_asset(file, "M_Base", None),
            Ok("/Engine/Materials/M_Base".into())
        );
        assert!(FPackageName::legacy_asset(file, "M_Other", None).is_err());
        assert!(FPackageName::legacy_asset(file, "M_Base", Some("/Game/M_Wrong")).is_err());
        assert_eq!(
            FPackageName::legacy_asset(
                Path::new("Packs/Content/M_Base.uasset"),
                "M_Base",
                Some("/Game/Pack/M_Base")
            ),
            Ok("/Game/Pack/M_Base".into())
        );
        assert_eq!(
            FAssetRegistry::game_package(root, Path::new("Content/Art/Grid.uasset")),
            Ok("/Game/Art/Grid".into())
        );
        assert_eq!(
            FAssetRegistry::game_package(root, Path::new("Content/Maps/A.umap")),
            Ok("/Game/Maps/A".into())
        );
        for path in ["Outside/A.uasset", "Content/../A.uasset", "Content"] {
            assert!(FAssetRegistry::game_package(root, Path::new(path)).is_err());
        }
    })
    .map_err(|e| format!("Game package mount failed: {e}"))?;
    check("metadata base64", || {
        use ue_core::base64::FBase64;
        for (text, expected) in [("TWFu", "Man"), ("TWE=", "Ma"), ("TQ==", "M"), ("TQ", "M")] {
            assert_eq!(FBase64::decode(text), Ok(expected.as_bytes().to_vec()));
        }
        for invalid in ["AA=A", "A", "TQ=", "TZ==", "----", "TQ==="] {
            assert!(FBase64::decode(invalid).is_err());
        }
    })
    .map_err(|e| format!("Metadata decoding: {e}"))?;
    check("relative bounds", || {
        use ue_core::transform::{FQuat, FTransform};
        use ue_engine::partition::FWorldPartitionRelativeBounds;
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let parent = FTransform {
            rotation: FQuat([0., 0., r, r]),
            scale: [2., 3., 4.],
            translation: [10., 20., 30.],
        };
        let bounds = FWorldPartitionRelativeBounds {
            rotation: FQuat([0., 0., 0., 1.]),
            center: [2., 1., 0.],
            extents: [1., 2., 3.],
        };
        let (center, size) = bounds.world_box(parent);
        for (got, want) in center
            .into_iter()
            .chain(size)
            .zip([7., 24., 30., 12., 4., 24.])
        {
            assert!((got - want).abs() < 1e-10);
        }
        let absolute = parent.child(parent, [true, true, true]);
        assert_eq!(absolute.translation, parent.translation);
        assert_eq!(absolute.scale, parent.scale);
        assert_eq!(absolute.rotation.0, parent.rotation.0);
    })
    .map_err(|e| format!("World transforms: {e}"))?;
    check("typed properties", collision::tags).map_err(|e| format!("Property headers: {e}"))?;
    check("collision surfaces", collision::shapes)
        .map_err(|e| format!("Collision geometry: {e}"))?;
    let mut compact_result = Ok(());
    check("compact binary", || compact_result = compact_binary::run())
        .map_err(|e| format!("Time compact binary: {e}"))?;
    compact_result.map_err(|e| format!("Compact binary: {e}"))?;
    check("localization", localization::run).map_err(|e| format!("Localization failed: {e}"))?;
    check("editor bulk", compression::bulk).map_err(|e| format!("Editor bulk: {e}"))?;
    check("entropy", compression::entropy).map_err(|e| format!("Entropy: {e}"))?;
    check("ray instance masks", culling::run).map_err(|e| format!("Instance culling: {e}"))?;
    check("mesh hierarchy", compression::hierarchy).map_err(|e| format!("Hierarchy: {e}"))?;
    check("compressed payload", mesh::compressed).map_err(|e| format!("Compressed buffer: {e}"))?;
    check("material parameters", material::parameters)
        .map_err(|e| format!("Material overrides failed: {e}"))?;
    check("native material graph", material::graph)
        .map_err(|e| format!("Material graph failed: {e}"))?;
    let mut resolution_result = Ok(());
    check("screen percentage", || {
        resolution_result = screen_percentage()
    })
    .map_err(|e| format!("Time resolution fraction: {e}"))?;
    resolution_result.map_err(|e| format!("Resolution fraction failed: {e}"))?;
    check("GPU dump formats", light::dump_gpu).map_err(|e| format!("GPU dump formats: {e}"))?;
    check("primary camera", || {
        if let Err(error) = light::primary_camera() {
            panic!("Primary camera failed: {error}");
        }
    })
    .map_err(|e| format!("Primary camera check failed: {e}"))?;
    check("Lumen scalability", light::scalability).map_err(|e| format!("GI settings: {e}"))?;
    check("film curve", light::film).map_err(|e| format!("Film curve failed: {e}"))?;
    check("sky irradiance", light::sky_light).map_err(|e| format!("Sky irradiance failed: {e}"))?;
    check("directional light", light::component)
        .map_err(|e| format!("Light component failed: {e}"))?;
    check("rect light and IES", light::rect_and_ies)
        .map_err(|e| format!("Rect and IES light check failed: {e}"))?;
    check("post process controls", || {
        if let Err(error) = post_process::controls() {
            panic!("Post process controls failed: {error}");
        }
    })
    .map_err(|e| format!("Post process controls check failed: {e}"))?;
    light::rect_and_ies_assets().map_err(|e| format!("Rect and IES engine assets failed: {e}"))?;
    post_process::engine_assets().map_err(|e| format!("Post process assets failed: {e}"))?;
    check("material input", material::inputs).map_err(|e| format!("Material links failed: {e}"))?;
    let mut expr_result = Ok(());
    check("material expressions", || {
        expr_result = material_expressions::run()
    })
    .map_err(|e| format!("Material expression bench: {e}"))?;
    expr_result.map_err(|e| format!("Material expression checks failed: {e}"))?;
    let mut m1_6_result = Ok(());
    check("material expressions m1.6", || {
        m1_6_result = material_expressions_m1_6::run()
    })
    .map_err(|e| format!("Material M1.6 expression bench: {e}"))?;
    m1_6_result.map_err(|e| format!("Material M1.6 checks failed: {e}"))?;
    let mut world_m1_6_result = Ok(());
    check("level world render m1.6", || {
        world_m1_6_result = level_world_render_m1_6::run()
    })
    .map_err(|e| format!("Level/World/Render M1.6 bench: {e}"))?;
    world_m1_6_result.map_err(|e| format!("Level/World/Render M1.6 checks failed: {e}"))?;
    let mut decal_result = Ok(());
    check("decal", || decal_result = decal::run()).map_err(|e| format!("Decal bench: {e}"))?;
    decal_result.map_err(|e| format!("Decal checks failed: {e}"))?;
    check("mesh description", mesh::description).map_err(|e| format!("Mesh description: {e}"))?;
    check("template packs", collision::packs).map_err(|e| format!("Content roots: {e}"))?;
    check("time limits", || {
        for limit in [Duration::from_millis(10), Duration::from_secs(5)] {
            assert!(test_mode::budget("case", limit, limit).is_err());
            assert!(test_mode::budget("case", limit - Duration::from_nanos(1), limit).is_ok());
        }
    })
}

/// Construct an independently hashed editor package without any imported objects.
fn empty_package() -> Vec<u8> {
    let mut bytes = vec![0u8; 260];
    for (offset, value) in [
        (0, 0x9e2a83c1u32),
        (4, (-9i32) as u32),
        (12, 522),
        (16, 1018),
        (44, 256),
        (256, 0x9e2a83c1),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let digest = blake3::hash(&bytes);
    bytes[24..44].copy_from_slice(&digest.as_bytes()[..20]);
    bytes
}

/// Exercise fixed-width edits against an independently hashed, empty resource table.
fn package_access() {
    use core_uobject::{package::FPackage, save::FSavePackage};
    let mut bytes = empty_package();
    let original = bytes.clone();
    assert!(FSavePackage::set_private(&mut bytes, true).is_ok());
    assert_eq!(FPackage::read(&bytes).map(|p| p.summary.flags), Ok(0x800));
    assert_ne!(bytes[24..44], original[24..44]);
    assert!(FSavePackage::set_private(&mut bytes, false).is_ok());
    assert_eq!(bytes, original);
    bytes[200] ^= 1;
    assert!(FSavePackage::set_private(&mut bytes, true).is_err());
    assert_eq!(bytes[56..60], [0; 4]);
    bytes[60..64].copy_from_slice(&i32::MAX.to_le_bytes());
    assert!(FPackage::read(&bytes).is_err());
    for len in [0, 8, 24, 48, 128, 255] {
        assert!(FPackage::read(&bytes[..len]).is_err());
    }
}

/// Verify that a tag value cannot consume bytes from the dependency table.
fn registry() {
    use asset_registry::FPackageReader;
    use core_uobject::package::{FPackageFileSummary, Table};
    let mut data = vec![0; 12];
    data.extend(1i32.to_le_bytes());
    for text in ["Asset", "/Script/Test.Type", "Key", "Value"] {
        if text == "Key" {
            data.extend(1i32.to_le_bytes());
        }
        data.extend(((text.len() + 1) as i32).to_le_bytes());
        data.extend(text.as_bytes());
        data.push(0);
    }
    let end = data.len() as i64;
    data[4..12].copy_from_slice(&end.to_le_bytes());
    let empty = Table {
        count: 0,
        offset: 0,
    };
    let summary = FPackageFileSummary {
        ue4: 522,
        ue5: 1018,
        fortnite_main: None,
        custom_versions: Vec::new(),
        name: "/Game/Test".into(),
        flags: 0,
        flags_offset: 0,
        header: data.len(),
        thumbnails: 0,
        asset_registry: 4,
        bulk_data_start: 0,
        soft_object_paths: empty,
        names: empty,
        imports: empty,
        exports: empty,
    };
    let Ok(rows) = FPackageReader::records(&data, &summary) else {
        panic!("Valid registry rejected");
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].tags["Key"], "Value");
    for offset in [end - 1, end + 1, 0, i64::MAX] {
        data[4..12].copy_from_slice(&offset.to_le_bytes());
        assert!(FPackageReader::records(&data, &summary).is_err());
    }
}

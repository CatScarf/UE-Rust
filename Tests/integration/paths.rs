use level_editor::{Action, BrowserAction, Panel, PathAction, SLevelEditor};
use ue_core::FIntPoint as Point;

/// Resolve a browser widget inside its live dock.
fn hit(e: &SLevelEditor, x: i32, y: i32) -> Option<Action> {
    let p = Point { x, y };
    e.paint(1920, 1080, p).at(p)
}

/// Navigate by clicking visible path controls.
fn click(e: &mut SLevelEditor, action: Action) -> Result<(), String> {
    let frame = e.paint(1920, 1080, Point::default());
    let slot = frame
        .anchor(action)
        .ok_or("Browser command is not visible")?;
    let p = Point {
        x: slot.min.x + slot.width() / 2,
        y: slot.min.y + slot.height() / 2,
    };
    if frame.at(p) != Some(action) {
        return Err("Browser command is covered".into());
    }
    e.execute(action);
    Ok(())
}

/// Verify recursive path scoping, history branching and stable asset indices.
pub fn run() -> Result<(), String> {
    let mut registry = asset_registry::FAssetRegistry::default();
    for (i, dir) in [
        "Artistic",
        "Art",
        "Art/Tiles",
        "Art/Wood",
        "Art/Wood/Trim",
        "Audio",
        "B",
        "C",
        "D",
        "E",
        "F",
        "G",
    ]
    .iter()
    .enumerate()
    {
        registry.assets.push(asset_registry::FAssetData {
            path: format!("Item{i}.uasset").into(),
            name: format!("Item{i}"),
            package_name: format!("/Game/{dir}/Item{i}"),
            class: "Texture2D".into(),
            records: Vec::new(),
            thumbnail: None,
            names: 1,
            imports: 0,
            exports: 0,
        });
    }
    let mut e = SLevelEditor::new("Headless".into());
    e.set_content("Project".into(), registry, None);
    let bounds = e
        .panel(1920, 1080, Panel::Content)
        .ok_or("Missing Content dock")?;
    let tiles = |e: &SLevelEditor| {
        let frame = e.paint(1920, 1080, Point { x: 250, y: 900 });
        (0..12)
            .filter(|&i| {
                frame
                    .anchor(Action::Asset(i))
                    .is_some_and(|r| frame.at(r.min) == Some(Action::Asset(i)))
            })
            .collect::<Vec<_>>()
    };
    let content = e
        .panel_content(1920, 1080, Panel::Content)
        .ok_or("Missing browser content")?;
    let window = ue_core::FIntRect::new(0, 0, 1920, 1080);
    let pointer = Point { x: 400, y: 900 };
    let root = e.paint(1920, 1080, pointer);
    let folder = root
        .anchor(Action::FolderTile(1))
        .ok_or("Missing Art folder")?;
    let over = Point {
        x: folder.min.x + 8,
        y: folder.min.y + 8,
    };
    let legend = e
        .paint(1920, 1080, over)
        .icon_tip()
        .ok_or("Missing folder legend")?;
    assert!(legend.owner == Some(Action::FolderTile(1)));
    assert!(tiles(&e).is_empty());
    e.execute(Action::Search);
    for ch in "item".chars() {
        e.character(ch);
    }
    let before = e
        .paint(1920, 1080, pointer)
        .anchor(Action::Asset(0))
        .ok_or("Missing medium tile")?;
    assert!(e.zoom_content(window, pointer, 1., false));
    let after = e
        .paint(1920, 1080, pointer)
        .anchor(Action::Asset(0))
        .ok_or("Missing enlarged tile")?;
    assert!(after.width() > before.width());
    for _ in 0..3 {
        assert!(e.zoom_content(window, pointer, 1., true));
    }
    let initial_tiles = tiles(&e);
    assert!(!initial_tiles.is_empty() && initial_tiles.len() < 12);
    e.scroll_content(content, pointer, 3);
    let scrolled = e.paint(1920, 1080, pointer);
    let tile = scrolled
        .anchor(Action::Asset(0))
        .ok_or("Missing clipped tile")?;
    let track = scrolled
        .anchor(Action::ScrollBar(Panel::Content))
        .ok_or("Missing scroll track")?;
    assert!(tile.height() < track.height());
    let over = Point {
        x: tile.min.x + 8,
        y: tile.min.y + 4,
    };
    let hovered = e.paint(1920, 1080, over);
    let tip = hovered
        .icon_tip()
        .ok_or("Missing visible thumbnail legend")?;
    assert_eq!(tip.anchor.min.y, track.min.y);
    assert!(hovered.at(over) == Some(Action::Asset(0)));
    let above = Point {
        y: tile.min.y - 1,
        ..over
    };
    assert!(
        e.paint(1920, 1080, above)
            .icon_tip()
            .is_none_or(|t| t.owner != Some(Action::Asset(0)))
    );
    e.scroll_content(content, pointer, 80);
    assert_eq!(tiles(&e).last(), Some(&11));
    e.execute(Action::ClearSearch);
    assert!(hit(&e, over.x, over.y) == Some(Action::FolderTile(1)));
    e.execute(Action::FolderTile(1));
    assert!(tiles(&e).is_empty());
    e.open_browser_folder(1);
    assert_eq!(tiles(&e), [1]);
    click(&mut e, Action::Path(PathAction::Visit(3))).map_err(|e| format!("Wood folder: {e}"))?;
    assert_eq!(tiles(&e), [3]);
    click(&mut e, Action::Path(PathAction::History(-1))).map_err(|e| format!("Back: {e}"))?;
    assert_eq!(tiles(&e), [1]);
    click(&mut e, Action::Path(PathAction::History(1))).map_err(|e| format!("Forward: {e}"))?;
    assert_eq!(tiles(&e), [3]);
    click(&mut e, Action::Path(PathAction::Visit(0)))
        .map_err(|e| format!("Root breadcrumb: {e}"))?;
    assert!(tiles(&e).is_empty());
    click(&mut e, Action::Path(PathAction::History(-1)))
        .map_err(|e| format!("Return to Wood: {e}"))?;
    click(&mut e, Action::Path(PathAction::Visit(1))).map_err(|e| format!("New branch: {e}"))?;
    assert!(
        e.paint(1920, 1080, bounds.min)
            .anchor(Action::Path(PathAction::History(1)))
            .is_none()
    );
    click(&mut e, Action::Search).map_err(|e| format!("Scoped search: {e}"))?;
    for ch in "trim".chars() {
        e.character(ch);
    }
    assert_eq!(tiles(&e), [4]);
    e.execute(Action::ClearSearch);
    click(&mut e, Action::Path(PathAction::Expand(1))).map_err(|e| format!("Collapse Art: {e}"))?;
    click(&mut e, Action::Path(PathAction::Visit(5))).map_err(|e| format!("Artistic: {e}"))?;
    assert_eq!(tiles(&e), [0]);
    e.scroll_content(content, Point { x: 60, y: 960 }, 80);
    click(&mut e, Action::Path(PathAction::Visit(12))).map_err(|e| format!("Last path: {e}"))?;
    assert_eq!(tiles(&e), [11]);
    click(&mut e, Action::Path(PathAction::Search))
        .map_err(|e| format!("Focus path filter: {e}"))?;
    for ch in "WoOd trim".chars() {
        e.character(ch);
    }
    assert_eq!(tiles(&e), [11]);
    let filtered = e.paint(1920, 1080, bounds.min);
    for id in [1, 3, 4] {
        assert!(
            filtered
                .anchor(Action::Path(PathAction::Visit(id)))
                .is_some()
        );
    }
    assert!(
        filtered
            .anchor(Action::Path(PathAction::Visit(2)))
            .is_none()
    );
    assert!(e.search_key(27));
    assert_eq!(tiles(&e), [11]);
    e.execute(Action::Browser(BrowserAction::SaveCollection));
    e.execute(Action::Path(PathAction::Visit(0)));
    e.execute(Action::Browser(BrowserAction::Collection(0)));
    assert_eq!(tiles(&e), [11]);
    e.execute(Action::Path(PathAction::Visit(0)));
    e.execute(Action::Browser(BrowserAction::Filter(Some(0))));
    assert!(!tiles(&e).is_empty());
    Ok(())
}

use material_editor::{FMaterialInstanceEditor, MaterialAction};
use ue_core::FIntRect as Rect;
use ue_engine::material_input::{FMaterialGraph, FMaterialInputs};

/// Adjust the preview, change its dock dimensions and restore the source values.
pub fn run() -> Result<(), String> {
    let panel = Rect::new(100, 200, 555, 765);
    let inputs = FMaterialInputs {
        base_color: [0.2, 0.4, 0.6],
        roughness: 0.4,
        metallic: 0.7,
    };
    let graph = FMaterialGraph {
        layers: vec!["/Game/Color".into()],
        instances: Vec::new(),
        surface: Ok(inputs),
    };
    let mut editor = FMaterialInstanceEditor::new(graph);
    assert!(editor.scene(Rect::new(0, 0, 90, 110)).is_none());
    let start = editor.scene(panel).ok_or("Preview missing")?;
    assert_eq!(start.inputs, inputs);
    assert_eq!(start.rect, Rect::new(109, 268, 546, 470));
    assert!(editor.mesh_override().is_none());
    editor.execute(MaterialAction::Light(45));
    editor.execute(MaterialAction::Exposure(4));
    editor.execute(MaterialAction::Roughness(50));
    editor.execute(MaterialAction::Metallic(-40));
    editor.execute(MaterialAction::Meshes);
    let edited = editor.scene(panel).ok_or("Edited preview missing")?;
    assert_ne!(start.light, edited.light);
    assert_eq!(edited.exposure, 2.);
    assert_eq!(edited.inputs.metallic, 0.);
    assert_eq!(edited.inputs.roughness, 1.);
    assert_eq!(editor.mesh_override(), Some(edited.inputs));
    editor.execute(MaterialAction::Reset);
    assert_eq!(
        editor.scene(panel).ok_or("Reset preview missing")?.inputs,
        inputs
    );
    assert!(editor.mesh_override().is_none());
    let unsupported = FMaterialGraph {
        layers: Vec::new(),
        instances: Vec::new(),
        surface: Err("Unsupported node".into()),
    };
    assert!(
        FMaterialInstanceEditor::new(unsupported)
            .scene(panel)
            .is_none()
    );
    Ok(())
}

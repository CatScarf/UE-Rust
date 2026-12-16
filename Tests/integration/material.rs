use material_editor::{FMaterialInstanceEditor, MaterialAction};
use ue_core::FIntRect as Rect;
use ue_engine::material_input::{FMaterialGraph, FMaterialInputs};

/// Adjust the preview, change its dock dimensions and restore the source values.
pub fn run() -> Result<(), String> {
    let stack = slate::SDockingTabStack::new(level_editor::Panel::Details);
    let panel = stack.content(Rect::new(100, 200, 555, 765));
    let inputs = FMaterialInputs {
        base_color: [0.2, 0.4, 0.6],
        roughness: 0.4,
        metallic: 0.7,
        specular: 0.5,
    };
    let graph = FMaterialGraph {
        layers: vec!["/Game/Color".into()],
        instances: Vec::new(),
        surface: Ok(ue_engine::material_input::FMaterialResource {
            inputs,
            two_sided: false,
            sky_terms: 0,
            cast_ray_traced_shadows: true,
            program: None,
        }),
    };
    let mut editor = FMaterialInstanceEditor::new(graph);
    assert!(editor.scene(Rect::new(0, 0, 90, 110)).is_none());
    let compact = stack.content(Rect::new(0, 0, 252, 400));
    let fitted = editor.scene(compact).ok_or("Compact preview missing")?;
    assert_eq!(fitted.rect, Rect::new(9, 98, 243, 196));
    editor.execute(MaterialAction::Parameters(true));
    assert!(editor.scene(compact).is_none());
    assert!(editor.scene(panel).is_some());
    editor.execute(MaterialAction::Parameters(false));
    let start = editor.scene(panel).ok_or("Preview missing")?;
    assert_eq!(start.inputs, inputs);
    assert_eq!(start.rect, Rect::new(109, 268, 546, 444));
    assert!(editor.mesh_override().is_none());
    editor.execute(MaterialAction::Light(45));
    editor.execute(MaterialAction::Exposure(4));
    editor.execute(MaterialAction::Roughness(50));
    editor.execute(MaterialAction::Metallic(-40));
    editor.execute(MaterialAction::Specular(5));
    editor.execute(MaterialAction::Meshes);
    let edited = editor.scene(panel).ok_or("Edited preview missing")?;
    assert_ne!(start.light, edited.light);
    assert_eq!(edited.exposure, 2.);
    assert_eq!(edited.inputs.metallic, 0.);
    assert_eq!(edited.inputs.specular, 0.75);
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

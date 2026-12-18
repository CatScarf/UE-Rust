use paper2d::{EFlipbookCollisionMode, FPaperFlipbookKeyFrame, PAPER_AXIS_Z};
use paper2d::{UPaperFlipbook, UPaperSprite, UPaperSpriteComponent};

/// Verify flipbook timing, wrapping, clamping, and empty edge cases.
fn flipbook_playback() {
    let empty = UPaperFlipbook::default();
    assert_eq!(empty.get_num_frames(), 0);
    assert_eq!(empty.get_total_duration(), 0.);
    assert_eq!(empty.get_sprite_at_time(0.5, false), None);

    let flipbook = UPaperFlipbook {
        frames_per_second: 10.,
        key_frames: vec![
            FPaperFlipbookKeyFrame {
                sprite: Some("/Game/A".into()),
                frame_run: 2,
            },
            FPaperFlipbookKeyFrame {
                sprite: Some("/Game/B".into()),
                frame_run: 3,
            },
        ],
        default_material: "/Paper2D/MaskedUnlitSpriteMaterial".into(),
        collision_source: EFlipbookCollisionMode::FirstFrameCollision,
    };
    assert_eq!(flipbook.get_num_frames(), 5);
    assert!((flipbook.get_total_duration() - 0.5).abs() < 1e-6);
    assert_eq!(flipbook.get_sprite_at_frame(0), Some("/Game/A"));
    assert_eq!(flipbook.get_sprite_at_frame(1), Some("/Game/A"));
    assert_eq!(flipbook.get_sprite_at_frame(2), Some("/Game/B"));
    assert_eq!(flipbook.get_sprite_at_time(0.15, false), Some("/Game/A"));
    assert_eq!(flipbook.get_sprite_at_time(0.25, false), Some("/Game/B"));
    assert_eq!(flipbook.get_sprite_at_time(0.65, false), Some("/Game/A"));
    assert_eq!(flipbook.get_sprite_at_time(0.65, true), Some("/Game/B"));
    assert_eq!(flipbook.get_sprite_at_time(-0.1, true), Some("/Game/A"));
}

/// Verify PaperSprite XZ triangulation, split material sections, and linear vertex tint.
fn sprite_mesh_and_slots() -> Result<(), String> {
    let sprite = UPaperSprite {
        source_uv: [0., 0.],
        source_dimension: [16., 16.],
        baked_source_uv: [0., 0.],
        baked_source_dimension: [16., 16.],
        baked_source_texture: Some("/Game/T_Sprite".into()),
        additional_source_textures: vec![],
        default_material: "/Paper2D/MaskedUnlitSpriteMaterial".into(),
        alternate_material: Some("/Game/CustomAltMat".into()),
        alternate_material_split_index: 3,
        pixels_per_unreal_unit: 1.,
        pivot_mode: Default::default(),
        custom_pivot_point: [0., 0.],
        body_setup_export: 0,
        sockets: vec![],
        baked_render_data: vec![
            [-1., 1., 0., 0.],
            [1., 1., 1., 0.],
            [1., -1., 1., 1.],
            [-2., 2., 0., 0.],
            [2., 2., 1., 0.],
            [2., -2., 1., 1.],
        ],
    };
    let slots = sprite.material_slots();
    assert_eq!(
        slots,
        vec![
            "/Paper2D/MaskedUnlitSpriteMaterial".to_string(),
            "/Game/CustomAltMat".to_string(),
        ]
    );
    let mats =
        UPaperSpriteComponent::resolve_materials(&sprite, &[Some("/Game/CustomPrimary".into())]);
    assert_eq!(
        mats,
        vec![
            "/Game/CustomPrimary".to_string(),
            "/Game/CustomAltMat".to_string(),
        ]
    );
    let mesh = UPaperSpriteComponent::to_procedural_mesh(&sprite, [1.0, 0.1176, 0.0, 1.0])?;
    assert_eq!(mesh.sections().len(), 2);
    let v0 = mesh.sections()[0].vertices()[0];
    assert_eq!(v0.position, [-1., 0., 1.]);
    assert_eq!(v0.normal, PAPER_AXIS_Z);
    assert!(v0.tangent.flip_tangent_y);
    assert_eq!(v0.uv[0], [0., 0.]);
    assert_eq!(v0.color, [255, 30, 0, 255]);
    Ok(())
}

/// Run fast Paper2D sprite geometry and flipbook playback checks.
pub fn run() -> Result<(), String> {
    flipbook_playback();
    sprite_mesh_and_slots()
}

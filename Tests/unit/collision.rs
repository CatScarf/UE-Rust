use core_uobject::{property::FPropertyTag, resource::FNameMap};
use ue_core::{archive::FArchive, transform::FQuat};
use ue_engine::{FSceneView, box_elem::FKBoxElem};

/// Exercise both tag layouts and ensure truncated lists cannot escape their script span.
pub fn tags() {
    let names = FNameMap(vec!["None".into(), "Body".into(), "ObjectProperty".into()]);
    for version in [1004, 1017] {
        let mut bytes = Vec::new();
        let words = if version >= 1012 {
            [1i32, 0, 2, 0, 0, 4]
        } else {
            [1, 0, 2, 0, 4, 0]
        };
        for word in words {
            bytes.extend(word.to_le_bytes());
        }
        bytes.push(0);
        bytes.extend((-7i32).to_le_bytes());
        bytes.extend([0; 8]);
        let Ok(fields) = FPropertyTag::fields(&mut FArchive::new(&bytes), &names, version) else {
            panic!("Tag rejected");
        };
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].types, ["ObjectProperty"]);
        assert_eq!(fields[0].data, (-7i32).to_le_bytes());
        for end in 0..bytes.len() {
            assert!(
                FPropertyTag::fields(&mut FArchive::new(&bytes[..end]), &names, version).is_err()
            );
        }
        bytes[0] = 200;
        assert!(FPropertyTag::fields(&mut FArchive::new(&bytes), &names, version).is_err());
    }
}

/// Verify oriented boxes, two-sided triangle picking and planar collision.
pub fn shapes() {
    let mut shape = FKBoxElem {
        center: [0., 0., 2.],
        rotation: FQuat::from_rotator([0., 90., 0.]),
        dimensions: [4., 2., 2.],
    };
    let hull = shape.hull();
    assert_eq!(hull.indices.len(), 12);
    let corner = hull.vertices[0];
    assert!((corner[0] - 1.).abs() < 1e-6);
    assert!((corner[1] + 2.).abs() < 1e-6);
    assert_eq!(corner[2], 1.);
    shape.dimensions[2] = 0.;
    assert_eq!(shape.hull().indices.len(), 2);
    let face = [[0., 0., 2.], [1., 0., 2.], [0., 1., 2.]];
    assert_eq!(
        FSceneView::triangle([0.2, 0.2, 0.], [0., 0., 1.], face),
        Some(2.)
    );
    assert_eq!(
        FSceneView::triangle([0.2, 0.2, 4.], [0., 0., -1.], face),
        Some(2.)
    );
    assert_eq!(
        FSceneView::triangle([0.8, 0.8, 0.], [0., 0., 1.], face),
        None
    );
    assert_eq!(
        FSceneView::triangle([0.2, 0.2, 0.], [1., 0., 0.], face),
        None
    );
    assert_eq!(
        FSceneView::triangle([0.2, 0.2, 3.], [0., 0., 1.], face),
        None
    );
}

/// Preserve repeated pack declarations and reject paths outside a mounted root.
pub fn packs() {
    use game_project_generation::UTemplateProjectDefs;
    let Ok(ini) = ue_core::config::FConfigFile::parse(b"[S]\nP=A\nP=B\n") else {
        panic!("INI rejected");
    };
    assert_eq!(ini.repeated("S", "P"), ["A", "B"]);
    assert_eq!(ini.values("S", "P"), ["B"]);
    assert_eq!(
        UTemplateProjectDefs::pack(r#"(MountName="Local",DetailLevels=("High","Standard"))"#),
        Ok(("Local", vec!["High", "Standard"]))
    );
    assert!(UTemplateProjectDefs::pack(r#"(MountName="../Bad",DetailLevels=("High"))"#).is_err());
    assert!(
        UTemplateProjectDefs::default()
            .resolve("/Game/../Outside")
            .is_err()
    );
}

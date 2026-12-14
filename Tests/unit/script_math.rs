use core_uobject::frame::{FFrame, ScriptObject, Value};
use ue_engine::character::ACharacter;

/// Execute serialized transform data and round-trip a location through native Blueprint pins.
pub fn run() -> Result<(), String> {
    let pkg = core_uobject::package::FPackage::read(&super::empty_package())
        .map_err(|e| format!("Load math package: {e}"))?;
    let mut bytes = vec![4, 0x2b];
    for n in [0.0_f64, 0., 0., 1., 10., 20., 30., 2., 3., 4.] {
        bytes.extend(n.to_le_bytes())
    }
    bytes.push(0x53);
    let function = core_uobject::UFunction {
        name: "Pose".into(),
        owner: 0,
        super_function: 0,
        children: Vec::new(),
        properties: Vec::new(),
        script: &bytes,
        bytecode_size: bytes.len(),
        flags: 0,
        event_graph_function: 0,
        event_graph_offset: 0,
    };
    let script = function
        .bytecode(&pkg)
        .map_err(|e| format!("Decode transform: {e}"))?;
    let mut frame = FFrame::new(&pkg, &function, &[]).map_err(|e| format!("Bind pose: {e}"))?;
    let mut c = ACharacter::default();
    let pose = frame
        .execute(&script, &mut c)
        .map_err(|e| format!("Read transform literal: {e}"))?;
    let mut parts = [pose, Value::Void, Value::Void, Value::Void];
    c.invoke("BreakTransform", &mut parts)
        .map_err(|e| format!("Split transform: {e}"))?;
    assert_eq!(parts[1], Value::Vector([10., 20., 30.]));
    parts[2] = c
        .invoke(
            "MakeRotator",
            &mut [Value::Float(0.), Value::Float(0.), Value::Float(90.)],
        )
        .map_err(|e| format!("Turn: {e}"))?;
    let transform = c
        .invoke("MakeTransform", &mut parts[1..])
        .map_err(|e| format!("Build pose: {e}"))?;
    let point = Value::Vector([1., 2., 3.]);
    let world = c
        .invoke("TransformLocation", &mut [transform.clone(), point])
        .map_err(|e| format!("To world: {e}"))?;
    let Value::Vector(v) = world else {
        return Err("Missing transformed location".into());
    };
    assert!(
        (v[0] - 4.).abs() < 1.0e-10 && (v[1] - 22.).abs() < 1.0e-10 && (v[2] - 42.).abs() < 1.0e-10
    );
    let local = c
        .invoke("InverseTransformLocation", &mut [transform, world])
        .map_err(|e| format!("To local: {e}"))?;
    let close = c
        .invoke(
            "EqualEqual_VectorVector",
            &mut [local, Value::Vector([1., 2., 3.]), Value::Float(1.0e-6)],
        )
        .map_err(|e| format!("Compare position: {e}"))?;
    assert_eq!(close, Value::Bool(true));
    let mirror = ue_core::transform::FTransform {
        scale: [-1., 1., 1.],
        ..ue_core::transform::FTransform::identity()
    };
    let turn = ue_core::transform::FTransform {
        rotation: ue_core::transform::FQuat::from_rotator([0., 90., 0.]),
        ..ue_core::transform::FTransform::identity()
    };
    let composed = mirror.child(turn, [false; 3]);
    let p = [2., 5., 3.];
    let expected = mirror.position(turn.position(p));
    let roundtrip = composed.relative_to(mirror);
    for (a, b) in [
        (composed.position(p), expected),
        (roundtrip.position(p), turn.position(p)),
    ] {
        assert!(a.into_iter().zip(b).all(|(x, y)| (x - y).abs() < 1.0e-10));
    }
    Ok(())
}

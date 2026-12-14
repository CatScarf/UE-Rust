use core_uobject::{
    frame::{FFrame, Value},
    script::{FExpression, FFieldPath, FScript, Operand},
};
use ue_engine::character::ACharacter;

/// Construct an expression inside the decoded graph fixture.
fn expr(token: u8, operands: Vec<Operand<'static>>) -> FExpression<'static> {
    FExpression {
        token,
        operands,
        offset: 0,
        end: 1,
        storage: 0..1,
    }
}

/// Address a graph local through a reflected field path.
fn local(name: &str) -> Operand<'static> {
    Operand::Expr(expr(
        0,
        vec![Operand::Property(FFieldPath {
            owner: 0,
            path: vec![name.into()],
        })],
    ))
}

/// Build a virtual library call with ordered pins.
fn call(name: &str, args: Vec<Operand<'static>>) -> FExpression<'static> {
    expr(
        0x1b,
        std::iter::once(Operand::Name(name.into()))
            .chain(args)
            .collect(),
    )
}

/// Execute a decoded graph with an array snapshot, reference edit and output pin.
pub(super) fn execute() {
    let Ok(pkg) = core_uobject::package::FPackage::read(&super::empty_package()) else {
        panic!("Array fixture package")
    };
    let mut function = core_uobject::UFunction {
        name: "Select".into(),
        owner: 0,
        super_function: 0,
        children: Vec::new(),
        properties: Vec::new(),
        script: &[
            4, 0x69, 1, 0, 16, 0, 0, 0, 0x26, 0x26, 15, 0, 0, 0, 0x27, 0x2d, 0x53,
        ],
        bytecode_size: 17,
        flags: 0,
        event_graph_function: 0,
        event_graph_offset: 0,
    };
    let mut character = ACharacter::default();
    let mut actor = enhanced_input::UEnhancedInputLibrary(&mut character);
    let Ok(mut frame) = FFrame::new(&pkg, &function, &[]) else {
        panic!("Array frame")
    };
    let Ok(select) = function.bytecode(&pkg) else {
        panic!("Switch fixture")
    };
    assert_eq!(frame.execute(&select, &mut actor), Ok(Value::Bool(true)));
    function.script = &[
        4, 0x65, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0x25, 0x26, 0x66, 0x53,
    ];
    function.bytecode_size = 18;
    let Ok(literal) = function.bytecode(&pkg) else {
        panic!("Literal array fixture")
    };
    frame.code = 0;
    let Ok(Value::Array(initial)) = frame.execute(&literal, &mut actor) else {
        panic!("Array initializer")
    };
    assert_eq!(initial.values(), &[Value::Int(0), Value::Int(1)]);
    frame
        .locals
        .insert("Snapshot".into(), Value::Array(initial));
    let zero = || Operand::Expr(expr(0x25, vec![]));
    let one = || Operand::Expr(expr(0x26, vec![]));
    let assign = |target, value| {
        expr(
            0x0f,
            vec![
                Operand::Property(FFieldPath {
                    owner: 0,
                    path: vec![],
                }),
                target,
                value,
            ],
        )
    };
    let mut statements = vec![
        expr(0x31, vec![local("Items"), zero(), one()]),
        assign(local("Copy"), local("Items")),
        call("Array_Append", vec![local("Items"), local("Snapshot")]),
        expr(
            0x0f,
            vec![
                Operand::Property(FFieldPath {
                    owner: 0,
                    path: vec![],
                }),
                Operand::Expr(expr(0x6b, vec![local("Items"), zero()])),
                one(),
            ],
        ),
        call("Array_RemoveItem", vec![local("Items"), zero()]),
        assign(local("Index"), zero()),
        assign(local("Sum"), zero()),
        expr(
            0x07,
            vec![
                Operand::Target(12),
                Operand::Expr(call(
                    "Less_IntInt",
                    vec![
                        local("Index"),
                        Operand::Expr(call("Array_Length", vec![local("Items")])),
                    ],
                )),
            ],
        ),
        call(
            "Array_Get",
            vec![local("Items"), local("Index"), local("Output")],
        ),
        assign(
            local("Sum"),
            Operand::Expr(call("Add_IntInt", vec![local("Sum"), local("Output")])),
        ),
        assign(
            local("Index"),
            Operand::Expr(call("Add_IntInt", vec![local("Index"), one()])),
        ),
        expr(0x06, vec![Operand::Target(7)]),
        expr(4, vec![local("Sum")]),
    ];
    for (pc, statement) in statements.iter_mut().enumerate() {
        statement.offset = pc;
        statement.end = pc + 1;
    }
    frame.code = 0;
    let graph = FScript {
        size: statements.len(),
        statements,
    };
    assert_eq!(frame.execute(&graph, &mut actor), Ok(Value::Int(3)));
    assert_eq!(frame.locals.get("Output"), Some(&Value::Int(1)));
    let Some(Value::Array(snapshot)) = frame.locals.get("Snapshot") else {
        panic!("Missing snapshot")
    };
    assert_eq!(frame.locals.get("Copy"), frame.locals.get("Snapshot"));
    assert_eq!(snapshot.values()[0], Value::Int(0));
}

#[path = "niagara_stateless_modules_batch1.rs"]
mod niagara_stateless_modules_batch1;
use niagara::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;
use niagara::niagara_stateless_expression_color::FNiagaraStatelessExpressionColor;
use niagara::niagara_stateless_expression_float::FNiagaraStatelessExpressionFloat;
use niagara::niagara_stateless_expression_vec2::FNiagaraStatelessExpressionVec2;
use niagara::niagara_stateless_expression_vec3::FNiagaraStatelessExpressionVec3;
use niagara::niagara_stateless_expression_vec4::FNiagaraStatelessExpressionVec4;

/// Execute unit tests for all 5 Niagara stateless expression evaluators (Float/Vec2/Vec3/Vec4/Color).
pub fn run() -> Result<(), String> {
    let mut ctx = FNiagaraStatelessEmitterDataBuildContext::default();

    // Constant folding + divide-by-zero protection for Float.
    let f_const = FNiagaraStatelessExpressionFloat::Divide(
        Box::new(FNiagaraStatelessExpressionFloat::Add(
            Box::new(FNiagaraStatelessExpressionFloat::Constant(3.0)),
            Box::new(FNiagaraStatelessExpressionFloat::Constant(5.0)),
        )),
        Box::new(FNiagaraStatelessExpressionFloat::Constant(2.0)),
    );
    let f_built = f_const.build(&mut ctx);
    if f_built != FNiagaraStatelessExpressionFloat::Constant(4.0) {
        return Err(format!("Float constant folding mismatch: {f_built:?}"));
    }
    let f_zero_div = FNiagaraStatelessExpressionFloat::Divide(
        Box::new(FNiagaraStatelessExpressionFloat::Constant(9.0)),
        Box::new(FNiagaraStatelessExpressionFloat::Constant(0.0)),
    );
    if f_zero_div.evaluate(&[]) != 0.0 {
        return Err("Float divide-by-zero should yield 0.0".to_string());
    }

    // Vec2 FromFloatBinding + Multiply.
    let v2_expr = FNiagaraStatelessExpressionVec2::Multiply(
        Box::new(FNiagaraStatelessExpressionVec2::FromFloatBinding {
            name: "User.Scale".to_string(),
            parameter_offset_bytes: 0,
        }),
        Box::new(FNiagaraStatelessExpressionVec2::Constant([2.0, 3.0])),
    );
    let v2_built = v2_expr.build(&mut ctx);
    let mut store = Vec::new();
    store.extend_from_slice(&4.0f32.to_le_bytes()); // offset 0 -> User.Scale
    if v2_built.evaluate(&store) != [8.0, 12.0] {
        return Err("Vec2 FromFloatBinding multiply mismatch".to_string());
    }

    // Vec3 Binding + Subtract.
    let v3_expr = FNiagaraStatelessExpressionVec3::Subtract(
        Box::new(FNiagaraStatelessExpressionVec3::Binding {
            name: "User.Offset".to_string(),
            parameter_offset_bytes: 0,
        }),
        Box::new(FNiagaraStatelessExpressionVec3::Constant([1.0, 2.0, 3.0])),
    );
    let v3_built = v3_expr.build(&mut ctx);
    for &v in &[5.0f32, 7.0, 9.0] {
        store.extend_from_slice(&v.to_le_bytes());
    }
    if v3_built.evaluate(&store) != [4.0, 5.0, 6.0] {
        return Err("Vec3 Binding subtract mismatch".to_string());
    }

    // Vec4 Binding + Divide with zero component.
    let v4_expr = FNiagaraStatelessExpressionVec4::Divide(
        Box::new(FNiagaraStatelessExpressionVec4::Binding {
            name: "User.Params".to_string(),
            parameter_offset_bytes: 0,
        }),
        Box::new(FNiagaraStatelessExpressionVec4::Constant([
            2.0, 0.0, 4.0, 5.0,
        ])),
    );
    let v4_built = v4_expr.build(&mut ctx);
    for &v in &[10.0f32, 20.0, 12.0, 25.0] {
        store.extend_from_slice(&v.to_le_bytes());
    }
    if v4_built.evaluate(&store) != [5.0, 0.0, 3.0, 5.0] {
        return Err("Vec4 Binding divide mismatch".to_string());
    }

    // Color FromFloatBinding + Add.
    let c_expr = FNiagaraStatelessExpressionColor::Add(
        Box::new(FNiagaraStatelessExpressionColor::FromFloatBinding {
            name: "User.Scale".to_string(),
            parameter_offset_bytes: 0,
        }),
        Box::new(FNiagaraStatelessExpressionColor::Constant([
            0.5, 1.0, 1.5, 2.0,
        ])),
    );
    let c_built = c_expr.build(&mut ctx);
    if c_built.evaluate(&store) != [4.5, 5.0, 5.5, 6.0] {
        return Err("Color FromFloatBinding add mismatch".to_string());
    }
    niagara_stateless_modules_batch1::run()?;
    Ok(())
}

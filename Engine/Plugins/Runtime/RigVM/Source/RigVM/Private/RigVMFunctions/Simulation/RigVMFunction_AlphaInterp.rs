use crate::{FRigVMMemory, FRigVMOperand as Arg, FRigVMValue as V};
use std::collections::HashMap;

/// Interpolate the alpha using the previous output of this specific node instance.
pub fn apply(
    memory: &mut FRigVMMemory,
    args: &[Arg],
    delta: f32,
    history: &mut HashMap<Arg, f32>,
) -> Result<(), String> {
    let &[
        value,
        scale,
        bias,
        map,
        input,
        output,
        clamp,
        min,
        max,
        interp,
        up,
        down,
        result,
        state,
    ] = args
    else {
        return Err("Invalid AlphaInterp signature".into());
    };
    let float = |arg| {
        memory
            .get(arg)
            .and_then(V::float)
            .map_err(|e| format!("Alpha input: {e}"))
    };
    let flag = |arg| match memory.get(arg)? {
        V::Bool(v) => Ok(*v),
        _ => Err("Invalid interpolation flag".to_owned()),
    };
    let range = |arg| -> Result<(f32, f32), String> {
        let data = memory.get(arg)?;
        Ok((data.member("Min")?.float()?, data.member("Max")?.float()?))
    };
    let mut x = float(value)?;
    if flag(map)? {
        let (a, b) = range(input)?;
        let (c, d) = range(output)?;
        let alpha = if (b - a).abs() <= 1e-8 {
            f32::from(x >= b)
        } else {
            (x - a) / (b - a)
        };
        x = c + (d - c) * alpha
    }
    x = x * float(scale)? + float(bias)?;
    if flag(clamp)? {
        x = x.max(float(min)?).min(float(max)?)
    }
    if flag(interp)? {
        if let Some(&previous) = history.get(&state) {
            let error = x - previous;
            let speed = float(if error > 0. { up } else { down })?;
            if speed > 0. && error * error >= 1e-8 {
                x = previous + error * (delta * speed).clamp(0., 1.)
            }
        }
        history.insert(state, x);
    }
    memory
        .set(result, V::Float(x))
        .map_err(|e| format!("Interpolation result: {e}"))
}

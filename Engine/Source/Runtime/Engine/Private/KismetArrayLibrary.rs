use core_uobject::frame::{FScriptArray, Value};

pub(crate) struct UKismetArrayLibrary;

impl UKismetArrayLibrary {
    /// Identify mutable thunk inputs separately from write-only output pins.
    pub(crate) fn references(name: &str) -> &'static [usize] {
        match name {
            "Array_Add" | "Array_AddUnique" | "Array_Append" | "Array_Insert" | "Array_Remove"
            | "Array_RemoveItem" | "Array_Clear" | "Array_Resize" | "Array_Reverse"
            | "Array_Set" | "Array_Swap" => &[0],
            _ => &[],
        }
    }

    /// Dispatch the generic array thunks using the actual VM inner value.
    pub(crate) fn invoke(name: &str, args: &mut [Value]) -> Result<Value, String> {
        let [Value::Array(array), params @ ..] = args else {
            return Err(format!("{name} requires a target array"));
        };
        let len = array.values().len() as i32;
        match (name, &mut *params) {
            ("Array_Length", []) => Ok(Value::Int(len)),
            ("Array_LastIndex", []) => Ok(Value::Int(len - 1)),
            ("Array_IsEmpty", []) => Ok(Value::Bool(len == 0)),
            ("Array_IsNotEmpty", []) => Ok(Value::Bool(len != 0)),
            ("Array_IsValidIndex", [Value::Int(i)]) => Ok(Value::Bool((0..len).contains(i))),
            ("Array_Identical", [Value::Array(b)]) => Ok(Value::Bool(array.identical(b))),
            ("Array_Contains", [item]) => Ok(Value::Bool(
                array.values().iter().any(|v| v.identical(item)),
            )),
            ("Array_Find", [item]) => Ok(Value::Int(
                array
                    .values()
                    .iter()
                    .position(|v| v.identical(item))
                    .map_or(-1, |i| i as i32),
            )),
            ("Array_Get", [Value::Int(i), out]) => {
                *out = if let Some(v) = array.values().get(*i as usize) {
                    v.clone()
                } else {
                    tracing::warn!(index = *i, len, "Array_Get outside array");
                    array
                        .reset_value()
                        .map_err(|e| format!("Reset output at {i}: {e}"))?
                };
                Ok(Value::Void)
            }
            _ => Self::mutate(name, array, params, len).map_err(|e| format!("Kismet {name}: {e}")),
        }
    }

    /// Apply ordered edits and preserve the original return convention of each node.
    fn mutate(
        name: &str,
        array: &mut FScriptArray,
        params: &mut [Value],
        len: i32,
    ) -> Result<Value, String> {
        match (name, &mut *params) {
            ("Array_Add" | "Array_AddUnique", [item]) => {
                if name == "Array_AddUnique" && array.values().iter().any(|v| v.identical(item)) {
                    return Ok(Value::Int(-1));
                }
                array
                    .insert(len as usize, item.clone())
                    .map_err(|e| format!("Add element: {e}"))?;
                return Ok(Value::Int(len));
            }
            ("Array_Append", [Value::Array(other)]) => array
                .append(other)
                .map_err(|e| format!("Append elements: {e}"))?,
            ("Array_RemoveItem", [item]) => return Ok(Value::Bool(array.remove_item(item))),
            ("Array_Clear", []) => array.clear(),
            ("Array_Reverse", []) => array.reverse(),
            ("Array_Insert", [item, Value::Int(index)]) => {
                if (0..=len).contains(index) {
                    array
                        .insert(*index as usize, item.clone())
                        .map_err(|e| format!("Insert item: {e}"))?;
                } else {
                    tracing::warn!(index = *index, len, "Array_Insert outside array")
                }
            }
            ("Array_Remove", [Value::Int(index)]) => {
                if !array.remove(*index as usize) {
                    tracing::warn!(index = *index, len, "Array_Remove outside array")
                }
            }
            ("Array_Resize", [Value::Int(size)]) => {
                if *size >= 0 {
                    array
                        .resize(*size as usize)
                        .map_err(|e| format!("Resize array: {e}"))?
                } else {
                    tracing::warn!(size = *size, "Negative Array_Resize size")
                }
            }
            ("Array_Set", [Value::Int(index), item, Value::Bool(grow)]) => {
                if *index >= 0 && (*index < len || *grow) {
                    array
                        .set(*index as usize, item.clone(), *grow)
                        .map_err(|e| format!("Set item: {e}"))?;
                } else {
                    tracing::warn!(index = *index, len, "Array_Set outside array")
                }
            }
            ("Array_Swap", [Value::Int(a), Value::Int(b)]) => {
                if !array.swap(*a as usize, *b as usize) {
                    tracing::warn!(first = *a, second = *b, len, "Array_Swap outside array")
                }
            }
            _ => {
                return Err(format!(
                    "Invalid {name} invocation with {} arguments",
                    params.len() + 1
                ));
            }
        }
        Ok(Value::Void)
    }
}

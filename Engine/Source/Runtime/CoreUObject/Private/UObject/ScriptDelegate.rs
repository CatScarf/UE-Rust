use super::{FExpression, FFrame, Operand, ScriptObject, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EDelegateOperation {
    Add,
    Remove,
    Clear,
}

impl FFrame<'_> {
    /// Evaluate a delegate lvalue without reading its invocation list as a scalar.
    fn delegate_address<'a>(
        &mut self,
        expression: &'a FExpression<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<(Value, &'a str), String> {
        let (owner, field) = match (expression.token, expression.operands.as_slice()) {
            (
                0x19 | 0x1a,
                [
                    Operand::Expr(receiver),
                    Operand::Bytes(_),
                    Operand::Property(_),
                    Operand::Expr(field),
                ],
            ) => {
                let owner = self
                    .eval(receiver, object)
                    .map_err(|e| format!("Delegate owner: {e}"))?;
                (owner, field)
            }
            _ => (Value::SelfObject, expression),
        };
        let (0x01, [Operand::Property(property)]) = (field.token, field.operands.as_slice()) else {
            return Err(format!("Unsupported delegate address at {}", field.offset));
        };
        let key = property.path.first().ok_or("Missing multicast property")?;
        Ok((owner, key))
    }

    /// Evaluate receiver and callback once, including side effects on a null destination.
    pub(super) fn mutate_delegate(
        &mut self,
        expression: &FExpression<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        let op = match expression.token {
            0x5c => EDelegateOperation::Add,
            0x62 => EDelegateOperation::Remove,
            0x5d => EDelegateOperation::Clear,
            token => return Err(format!("Invalid delegate opcode {token:#x}")),
        };
        let [Operand::Expr(slot), other @ ..] = expression.operands.as_slice() else {
            return Err("Missing multicast target".into());
        };
        let (owner, name) = self
            .delegate_address(slot, object)
            .map_err(|e| format!("Resolve multicast target: {e}"))?;
        let callback = match other {
            [] if op == EDelegateOperation::Clear => None,
            [Operand::Expr(source)] if op != EDelegateOperation::Clear => Some(
                self.eval(source, object)
                    .map_err(|e| format!("Evaluate callback for {name}: {e}"))?,
            ),
            _ => return Err(format!("Invalid {op:?} operands for {name}")),
        };
        if owner != Value::Object(0) {
            object
                .mutate_delegate(&owner, name, op, callback.as_ref())
                .map_err(|e| format!("{op:?} {name}: {e}"))?;
        }
        Ok(Value::Void)
    }
}

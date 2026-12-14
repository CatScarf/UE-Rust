use core_uobject::frame::Value;

pub(crate) struct UKismetMathLibrary;

impl UKismetMathLibrary {
    /// Evaluate integer loop control and arithmetic with fixed-width VM values.
    pub(crate) fn integer(name: &str, args: &[Value]) -> Option<Value> {
        use Value::{Bool, Int};
        Some(match (name, args) {
            ("Not_Int", [Int(n)]) => Int(!n),
            ("Abs_Int", [Int(n)]) => Int(n.wrapping_abs()),
            ("Min", [Int(a), Int(b)]) => Int(*a.min(b)),
            ("Max", [Int(a), Int(b)]) => Int(*a.max(b)),
            ("Clamp", [Int(n), Int(lo), Int(hi)]) => Int(if n < lo { *lo } else { *n.min(hi) }),
            (op, [Int(a), Int(b)]) => match op {
                "Add_IntInt" => Int(a.wrapping_add(*b)),
                "Subtract_IntInt" => Int(a.wrapping_sub(*b)),
                "Multiply_IntInt" => Int(a.wrapping_mul(*b)),
                "Divide_IntInt" | "Percent_IntInt" if *b == 0 => {
                    tracing::warn!(
                        operation = op,
                        numerator = *a,
                        "Zero divisor in Blueprint integer operation"
                    );
                    Int(0)
                }
                "Divide_IntInt" => Int(a.wrapping_div(*b)),
                "Percent_IntInt" => Int(a.wrapping_rem(*b)),
                "Less_IntInt" => Bool(a < b),
                "LessEqual_IntInt" => Bool(a <= b),
                "Greater_IntInt" => Bool(a > b),
                "GreaterEqual_IntInt" => Bool(a >= b),
                "EqualEqual_IntInt" => Bool(a == b),
                "NotEqual_IntInt" => Bool(a != b),
                "And_IntInt" => Int(a & b),
                "Or_IntInt" => Int(a | b),
                "Xor_IntInt" => Int(a ^ b),
                _ => return None,
            },
            _ => return None,
        })
    }
}

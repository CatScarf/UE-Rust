pub struct FBasicMathExpressionEvaluator;

struct Parser<'a> {
    rest: &'a str,
}

impl FBasicMathExpressionEvaluator {
    /// Evaluate an editor expression, injecting the old value before a compound operator.
    pub fn evaluate(text: &str, existing: f64) -> Result<f64, String> {
        let mut parser = Parser { rest: text.trim() };
        let value = if let [op @ (b'+' | b'-' | b'*' | b'/'), b'=', ..] = parser.rest.as_bytes() {
            let op = *op;
            parser.rest = &parser.rest[2..];
            parser.binary(existing, 0, 0, Some(op))
        } else {
            parser.expression(0, 0)
        }
        .map_err(|e| format!("Expression at byte {}: {e}", text.len() - parser.rest.len()))?;
        if !parser.rest.trim().is_empty() {
            return Err("Unexpected trailing input".into());
        }
        if !value.is_finite() {
            return Err("Non-finite expression result".into());
        }
        Ok(value)
    }
}

impl Parser<'_> {
    /// Read one unsigned decimal literal including an optional signed exponent.
    fn literal(&mut self) -> Result<f64, String> {
        let bytes = self.rest.as_bytes();
        let mut n = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        if bytes.get(n) == Some(&b'.') {
            n += 1;
            n += bytes[n..].iter().take_while(|b| b.is_ascii_digit()).count();
        }
        if matches!(bytes.get(n), Some(b'e' | b'E')) {
            n += 1;
            if matches!(bytes.get(n), Some(b'+' | b'-')) {
                n += 1;
            }
            n += bytes[n..].iter().take_while(|b| b.is_ascii_digit()).count();
        }
        let number = self.rest[..n]
            .parse::<f64>()
            .map_err(|e| format!("Expected number: {e}"))?;
        if !number.is_finite() {
            return Err("Number out of range".into());
        }
        self.rest = &self.rest[n..];
        Ok(number)
    }

    /// Bind unary operators to the following operand before binary arithmetic.
    fn expression(&mut self, min: u8, depth: usize) -> Result<f64, String> {
        if depth >= 64 {
            return Err("Expression nesting exceeds 64".into());
        }
        self.rest = self.rest.trim_start();
        let first = if let Some(rest) = self.rest.strip_prefix('(') {
            self.rest = rest;
            let value = self
                .expression(0, depth + 1)
                .map_err(|e| format!("Group: {e}"))?;
            self.rest = self
                .rest
                .trim_start()
                .strip_prefix(')')
                .ok_or("Missing closing parenthesis")?;
            value
        } else if let Some(rest) = self.rest.strip_prefix("sqrt") {
            self.rest = rest;
            let arg = self
                .expression(4, depth + 1)
                .map_err(|e| format!("Square root: {e}"))?;
            f64::from((arg as f32).sqrt())
        } else if let [sign @ (b'+' | b'-'), ..] = self.rest.as_bytes() {
            let negative = *sign == b'-';
            self.rest = &self.rest[1..];
            let operand = self
                .expression(4, depth + 1)
                .map_err(|e| format!("Unary sign: {e}"))?;
            if negative { -operand } else { operand }
        } else {
            self.literal().map_err(|e| format!("Operand: {e}"))?
        };
        self.binary(first, min, depth, None)
            .map_err(|e| format!("Arithmetic: {e}"))
    }

    /// Fold equal-precedence operators from the left except for exponentiation.
    fn binary(
        &mut self,
        mut value: f64,
        min: u8,
        depth: usize,
        mut assignment: Option<u8>,
    ) -> Result<f64, String> {
        loop {
            self.rest = self.rest.trim_start();
            let Some(op) = assignment.or_else(|| self.rest.as_bytes().first().copied()) else {
                break;
            };
            let precedence = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' | b'%' => 2,
                b'^' => 3,
                _ => break,
            };
            if precedence < min {
                break;
            }
            if assignment.take().is_none() {
                self.rest = &self.rest[1..];
            }
            let rhs = self
                .expression(precedence + u8::from(op != b'^'), depth + 1)
                .map_err(|e| format!("Right side of {}: {e}", char::from(op)))?;
            value = match op {
                b'+' => value + rhs,
                b'-' => value - rhs,
                b'*' => value * rhs,
                b'/' | b'%' if rhs == 0. => return Err("Zero divisor".into()),
                b'/' => value / rhs,
                b'%' => f64::from(value as f32 % rhs as f32),
                b'^' => f64::from((value as f32).powf(rhs as f32)),
                _ => return Err("Unknown operator".into()),
            };
            if !value.is_finite() {
                return Err("Non-finite arithmetic".into());
            }
        }
        Ok(value)
    }
}

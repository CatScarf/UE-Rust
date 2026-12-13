use std::cmp::Ordering;
use std::iter::Peekable;

/// Consume a decimal run and use the engine's negative sentinel for oversized values.
fn number(units: &mut Peekable<impl Iterator<Item = u16>>) -> i64 {
    let mut n = 0_u64;
    let mut overflow = false;
    while let Some(digit) = units.next_if(|c| (48..=57).contains(c)) {
        n = n.wrapping_mul(10).wrapping_add(u64::from(digit - 48));
        overflow |= n > i64::MAX as u64;
    }
    if overflow { -1 } else { n as i64 }
}

/// Compare numeric runs and ASCII case independently of underscores in Windows object names.
pub fn compare_natural_order(left: &str, right: &str) -> Ordering {
    let mut a = left.encode_utf16().peekable();
    let mut b = right.encode_utf16().peekable();
    loop {
        while a.next_if_eq(&95).is_some() {}
        while b.next_if_eq(&95).is_some() {}
        let x = a.peek().copied().unwrap_or(0);
        let y = b.peek().copied().unwrap_or(0);
        if x == 0 && y == 0 {
            return left
                .encode_utf16()
                .count()
                .cmp(&right.encode_utf16().count());
        }
        let order = if (48..=57).contains(&x) && (48..=57).contains(&y) {
            number(&mut a).cmp(&number(&mut b))
        } else {
            a.next();
            b.next();
            if x < 128 && y < 128 {
                (x as u8)
                    .to_ascii_lowercase()
                    .cmp(&(y as u8).to_ascii_lowercase())
            } else {
                x.cmp(&y)
            }
        };
        if !order.is_eq() {
            return order;
        }
    }
}

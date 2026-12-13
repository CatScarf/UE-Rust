use ubt::visual;

/// Check exact per-pixel counting at both frame boundaries.
fn main() -> Result<(), String> {
    let a = vec![0; (visual::WIDTH * visual::HEIGHT * 3) as usize];
    let mut b = a.clone();
    let last = b.len() - 1;
    b[0] = 1;
    b[1] = 5;
    b[last] = 255;
    let (count, diff) =
        visual::difference(&a, &b).map_err(|e| format!("Pixel comparison failed: {e}"))?;
    assert_eq!(count, 2);
    assert_eq!(b, diff);
    Ok(())
}

use ue_core::compact_binary::FCbFieldView;

/// Check native status objects, shared field tags and malformed nested lengths.
pub fn run() -> Result<(), String> {
    let mut body = b"\x87\x07dataDir\x07D:/Data\x85\x03ids\x05\x02\x08\x80\x80\x01".to_vec();
    body.extend_from_slice(b"\x83\x03env\x09\x87\x01a\x011\x01b\x012");
    let mut bytes = vec![2, body.len() as u8];
    bytes.extend(body);
    let root = FCbFieldView::read(&bytes).map_err(|e| format!("Read status: {e}"))?;
    zen::FZenServiceInstance::verify_directory(&bytes, std::path::Path::new("d:\\data\\"))
        .map_err(|e| format!("Match local cache directory: {e}"))?;
    assert!(
        zen::FZenServiceInstance::verify_directory(&bytes, std::path::Path::new("D:/Other"))
            .is_err()
    );
    let dir = root
        .get("dataDir")
        .map_err(|e| format!("Find directory: {e}"))?;
    assert_eq!(dir.and_then(FCbFieldView::as_str), Some("D:/Data"));
    assert!(
        root.get("DataDir")
            .map_err(|e| format!("Check case: {e}"))?
            .is_none()
    );
    let env = root
        .get("env")
        .map_err(|e| format!("Find environment: {e}"))?
        .ok_or("Missing environment")?;
    assert_eq!(
        env.get("b")
            .map_err(|e| format!("Find b: {e}"))?
            .and_then(FCbFieldView::as_str),
        Some("2")
    );
    for len in 0..bytes.len() {
        assert!(FCbFieldView::read(&bytes[..len]).is_err());
    }
    let mut long = vec![7, 0x80, 0x80];
    long.extend([b'x'; 128]);
    assert_eq!(
        FCbFieldView::read(&long)
            .map_err(|e| format!("Long string: {e}"))?
            .as_str()
            .map(str::len),
        Some(128)
    );
    assert!(FCbFieldView::read(&[8, 255, 255, 255, 255, 255, 255, 255, 255, 255]).is_ok());
    for invalid in [
        &[2, 6, 129, 1, b'a', 129, 1, b'a'][..],
        &[2, 1, 1],
        &[3, 1, 1],
        &[5, 2, 1, 12],
        &[4, 2, 2, 1],
        &[4, 2, 0, 1],
        &[7, 1, 255],
        &[7, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        &[1, 1],
        &[0x41],
        &[30, 0],
        &[31, 1, 2],
    ] {
        assert!(FCbFieldView::read(invalid).is_err(), "{invalid:?}");
    }
    Ok(())
}

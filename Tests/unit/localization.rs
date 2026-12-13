use ue_core::internationalization::{
    FCulture, FText, FTextLocalizationManager, FTextLocalizationResource,
};

/// Encode one native narrow localization key without sharing reader logic.
fn key(out: &mut Vec<u8>, text: &str) {
    out.extend(0u32.to_le_bytes());
    out.extend(((text.len() + 1) as i32).to_le_bytes());
    out.extend(text.as_bytes());
    out.push(0);
}

/// Write a synthetic optimized resource with a shared UTF-16 translation.
fn resource(version: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [0x7574140eu32, 0xfc034a67, 0x9d90154a, 0x1b7f37c3] {
        out.extend(v.to_le_bytes());
    }
    out.push(version);
    out.extend([0; 8]);
    out.extend(2u32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    key(&mut out, "Example");
    out.extend(2u32.to_le_bytes());
    for field in ["One", "Two"] {
        key(&mut out, field);
        out.extend(0xaf133017u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
    }
    let offset = out.len() as i64;
    out[17..25].copy_from_slice(&offset.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend((-4i32).to_le_bytes());
    for unit in [0x6d4bu16, 0xd83c, 0xdf0d, 0] {
        out.extend(unit.to_le_bytes());
    }
    out.extend(2i32.to_le_bytes());
    out
}

/// Verify script selection, key identity, source invalidation and malformed resources.
pub fn run() {
    for (locale, expected) in [
        ("zh_CN", "zh-Hans"),
        ("zh-TW", "zh-Hant"),
        ("en-US", "en-US"),
        ("../", "en"),
    ] {
        assert_eq!(FCulture::from_name(locale).name, expected);
    }
    assert_eq!(FText::source_hash("File"), 0xaf133017);
    for version in [2, 3] {
        let mut bytes = resource(version);
        let Ok(table) = FTextLocalizationResource::read(&bytes) else {
            panic!("Valid localization resource rejected")
        };
        assert_eq!(table.entries, 2);
        let manager = FTextLocalizationManager {
            culture: FCulture::from_name("zh-CN"),
            resources: vec![table],
        };
        let text = FText {
            namespace: "Example",
            key: "One",
            source: "File",
        };
        assert_eq!(manager.display(text), "\u{6d4b}\u{1f30d}");
        assert_eq!(
            manager.display(FText { key: "Two", ..text }),
            manager.display(text)
        );
        assert_eq!(
            manager.display(FText {
                source: "File changed",
                ..text
            }),
            "File changed"
        );
        assert_eq!(
            manager.display(FText {
                namespace: "Different",
                ..text
            }),
            "File"
        );
        assert_eq!(
            manager.display(FText {
                key: "Unknown",
                ..text
            }),
            "File"
        );
        for end in [0, 17, 25, 40, bytes.len() - 1] {
            assert!(FTextLocalizationResource::read(&bytes[..end]).is_err());
        }
        let pool = bytes.len() - 20;
        for p in [0, 16, 17, 25, pool - 4, pool + 11] {
            bytes[p] ^= if p == pool + 11 { 8 } else { 128 };
            assert!(
                FTextLocalizationResource::read(&bytes).is_err(),
                "Invalid byte {p} accepted"
            );
            bytes[p] ^= if p == pool + 11 { 8 } else { 128 };
        }
    }
}

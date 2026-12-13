use fontdue::{Font, FontSettings};
use std::{path::Path, sync::OnceLock};

pub struct FCompositeFont {
    regular: Font,
    bold: Font,
    fallback: Font,
}

static FACES: OnceLock<Result<FCompositeFont, String>> = OnceLock::new();

impl FCompositeFont {
    /// Load the external Slate typefaces once per process.
    pub fn initialize() -> Result<&'static Self, String> {
        FACES
            .get_or_init(Self::load)
            .as_ref()
            .map_err(|e| format!("Load composite font: {e}"))
    }

    /// Query initialized fonts without disk access during widget layout.
    pub fn current() -> Option<&'static Self> {
        FACES.get().and_then(|result| result.as_ref().ok())
    }

    /// Use system files only for standalone launches without an engine resource root.
    fn load() -> Result<Self, String> {
        let (dir, files) =
            if let Some(root) = std::env::var_os("UE_ENGINE_DIR").filter(|v| !v.is_empty()) {
                (
                    Path::new(&root).join("Content/Slate/Fonts"),
                    [
                        "Roboto-Regular.ttf",
                        "Roboto-Bold.ttf",
                        "DroidSansFallback.ttf",
                    ],
                )
            } else {
                let root = std::env::var_os("WINDIR").ok_or("Missing UE_ENGINE_DIR and WINDIR")?;
                let dir = Path::new(&root).join("Fonts");
                let fallback = if dir.join("msyh.ttc").is_file() {
                    "msyh.ttc"
                } else {
                    "seguisym.ttf"
                };
                (dir, ["segoeui.ttf", "segoeuib.ttf", fallback])
            };
        let read = |name: &str| {
            let path = dir.join(name);
            let bytes =
                std::fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
            Font::from_bytes(bytes, FontSettings::default())
                .map_err(|e| format!("Decode {}: {e}", path.display()))
        };
        Ok(Self {
            regular: read(files[0]).map_err(|e| format!("Regular face: {e}"))?,
            bold: read(files[1]).map_err(|e| format!("Bold face: {e}"))?,
            fallback: read(files[2]).map_err(|e| format!("Fallback face: {e}"))?,
        })
    }

    /// Choose the requested typeface before falling back to the CJK character map.
    pub fn face(&self, ch: char, bold: bool) -> &Font {
        let primary = if bold { &self.bold } else { &self.regular };
        if primary.lookup_glyph_index(ch) != 0 {
            primary
        } else {
            &self.fallback
        }
    }
}

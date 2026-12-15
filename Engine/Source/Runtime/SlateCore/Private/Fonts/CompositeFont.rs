use super::cache::FFreeTypeCache;
use std::{path::Path, sync::OnceLock};

pub struct FCompositeFont {
    buffers: [Vec<u8>; 5],
}

static FACES: OnceLock<Result<FCompositeFont, String>> = OnceLock::new();

impl FCompositeFont {
    /// Load the external Slate typefaces once per process.
    pub fn initialize() -> Result<&'static Self, String> {
        let font = FACES
            .get_or_init(Self::load)
            .as_ref()
            .map_err(|e| format!("Load composite font: {e}"))?;
        font.with_cache(|_| Ok(()))
            .map_err(|e| format!("Create font faces: {e}"))?;
        Ok(font)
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
                        "Roboto-Italic.ttf",
                        "DroidSansMono.ttf",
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
                (
                    dir,
                    [
                        "segoeui.ttf",
                        "segoeuib.ttf",
                        fallback,
                        "segoeuii.ttf",
                        "consola.ttf",
                    ],
                )
            };
        let read = |name: &str| {
            let path = dir.join(name);
            std::fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))
        };
        let [regular, bold, fallback, italic, mono] = files.map(read);
        Ok(Self {
            buffers: [
                regular.map_err(|e| format!("Regular face: {e}"))?,
                bold.map_err(|e| format!("Bold face: {e}"))?,
                fallback.map_err(|e| format!("Fallback face: {e}"))?,
                italic.map_err(|e| format!("Italic face: {e}"))?,
                mono.map_err(|e| format!("Mono face: {e}"))?,
            ],
        })
    }

    /// Borrow the current thread's mutable face slots for one text operation.
    pub(super) fn with_cache<T>(
        &'static self,
        run: impl FnOnce(&mut FFreeTypeCache) -> Result<T, String>,
    ) -> Result<T, String> {
        FFreeTypeCache::with(&self.buffers, run).map_err(|e| format!("Composite font: {e}"))
    }
}

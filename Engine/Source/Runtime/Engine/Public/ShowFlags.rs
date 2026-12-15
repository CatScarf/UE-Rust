#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FEngineShowFlags {
    pub grid: bool,
    pub light_radius: bool,
    pub mesh_edges: bool,
    pub fog: bool,
    pub vignette: bool,
    pub billboard_sprites: bool,
    pub cameras: bool,
}

impl FEngineShowFlags {
    /// Initialize the viewport features shared by the editor and game rendering paths.
    pub fn new(editor: bool) -> Self {
        Self {
            grid: editor,
            light_radius: editor,
            mesh_edges: false,
            fog: true,
            vignette: true,
            billboard_sprites: true,
            cameras: editor,
        }
    }
}
